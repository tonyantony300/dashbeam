//! `up`, `stop` and `status`: running the node and reporting on it.

use super::follow::save_dir;
use super::output::{format_duration, peer_name, status_str};
use super::*;

/// Logs to stderr: the node's info lines in the background log (and with
/// `quiet` false); in a terminal running `up`, only our own warnings, since
/// networking libraries warn about every failed handshake. `RUST_LOG` wins.
pub(super) fn init_tracing(background: bool, quiet: bool) {
    use tracing_subscriber::EnvFilter;
    let default = if quiet && !background {
        "off,agent=warn,dashbeam_cli=warn,engine=warn,native=warn,protocol=warn"
    } else {
        "warn,agent=info,dashbeam=info,dashbeam_cli=info"
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default));
    let ansi = !background && std::io::stderr().is_terminal();
    // Targets name internal crates (`agent::service`); show them only when
    // RUST_LOG asks for detail.
    let targets = std::env::var_os("RUST_LOG").is_some();
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(targets)
        .with_writer(std::io::stderr)
        .with_ansi(ansi)
        .try_init();
}

pub(super) async fn up(dir: &Path, args: UpArgs, iroh_secret_was_set: bool) -> Result<i32> {
    init_tracing(args.background, !args.verbose);
    ipc::check_socket_path(dir)?;
    let interactive = !args.background && std::io::stdin().is_terminal();
    let lock = match NodeLock::acquire(dir) {
        Ok(lock) => lock,
        Err(e) if e.to_string().contains("already running") => {
            // A person at a terminal wants this node here; scripts keep exit 2.
            let taken = match interactive {
                true => take_over(dir).await?,
                false => None,
            };
            match taken {
                Some(lock) => lock,
                None => {
                    if !interactive {
                        eprintln!(
                            "dashbeam: a node is already running{}",
                            agent::paths::for_custom_dir(dir)
                        );
                    }
                    return Ok(EXIT_ALREADY_RUNNING);
                }
            }
        }
        Err(e) => return Err(e),
    };
    if iroh_secret_was_set {
        tracing::warn!("IROH_SECRET is set but ignored by dashbeam");
    }
    // Our own blob-store root, cleared under the lock: nothing else uses it.
    let tmp = agent::paths::temp_path(dir);
    std::fs::create_dir_all(&tmp).with_context(|| format!("create {}", tmp.display()))?;
    let _ = engine::storage::TEMP_DIR.set(tmp.clone());
    let swept = agent::tempstore::sweep_all(&tmp);
    if swept > 0 {
        tracing::info!(swept, "removed blob stores left by a previous run");
    }
    let mut config = AgentConfig::load(dir)?;
    if let Some(name) = args.name {
        config.name = Some(name);
    }
    if let Some(d) = &args.receive_dir {
        let d = save_dir(Some(d.clone()))?;
        config.receive_dir = Some(d);
    }
    // Automatic receives land in Downloads, like the app, unless configured.
    if config.receive_dir.is_none() {
        config.receive_dir = agent::paths::desktop_receive_dir(dir);
    }
    let receive_dir = config.receive_dir(dir);
    let approver: Arc<dyn Approver> = if interactive {
        Arc::new(
            TtyApprover::new(Duration::from_secs(config.invite_timeout_secs))
                .saving_into(receive_dir.clone()),
        )
    } else {
        Arc::new(DenyAll)
    };
    let started_by = if args.background {
        StartedBy::Auto
    } else {
        StartedBy::Hand
    };
    let visibility = match args.discoverable {
        true => agent::config::DiscoverabilitySetting::Everyone,
        false => config.discoverability,
    };
    let svc = AgentService::start(AgentOptions {
        data_dir: dir.to_path_buf(),
        config,
        allow_agent_pairing: args.dangerously_allow_agent_pairing,
        discoverable_override: args.discoverable,
        approver,
    })
    .await?;
    let staged = svc.staged_stores().clone();
    let pruner = tokio::spawn(async move {
        let mut tick = tokio::time::interval(agent::tempstore::PRUNE_EVERY);
        loop {
            tick.tick().await;
            let (dir, staged) = (tmp.clone(), staged.clone());
            let pruned = tokio::task::spawn_blocking(move || {
                use agent::tempstore::{prune_stale, prune_stale_staged, STALE_AFTER};
                prune_stale(&dir, STALE_AFTER) + prune_stale_staged(&staged, STALE_AFTER)
            })
            .await
            .unwrap_or(0);
            if pruned > 0 {
                tracing::info!(pruned, "removed stale partial downloads");
            }
        }
    });
    let server = match ipc::Server::bind(svc.clone(), started_by) {
        Ok(s) => s,
        Err(e) => {
            let _ = svc.shutdown().await;
            return Err(e);
        }
    };
    let me = svc.identity();
    tracing::info!(
        socket = %server.socket_path().display(),
        interactive,
        "dashbeam node \"{}\" is up ({})",
        me.display_name,
        me.endpoint_id
    );
    let reporter = (!args.background).then(|| {
        print_up_banner(&me, visibility, interactive, &receive_dir);
        tokio::spawn(report_activity(svc.clone()))
    });
    let served = server.run(shutdown_signal()).await;
    tracing::info!("shutting down");
    if let Some(r) = reporter {
        r.abort();
        eprintln!("stopping…");
    }
    pruner.abort();
    let stopped = svc.shutdown().await;
    drop(lock);
    served?;
    stopped?;
    Ok(0)
}

/// What a person sees when `up` starts in the foreground.
fn print_up_banner(
    me: &DeviceInfo,
    visibility: agent::config::DiscoverabilitySetting,
    interactive: bool,
    receive_dir: &Path,
) {
    use agent::config::DiscoverabilitySetting as Vis;
    let name = safe(&me.display_name);
    eprintln!(
        "dashbeam is running as \"{name}\", verification code {}",
        short_fingerprint(&me.endpoint_id)
    );
    eprintln!(
        "{}",
        match visibility {
            Vis::Everyone => format!("devices on this network see it as \"{name}\""),
            Vis::PairedOnly => "only paired devices on this network see it".to_string(),
            Vis::Off => "hidden from devices on this network".to_string(),
        }
    );
    eprintln!(
        "files are saved in {}/<sender>/ (--receive-dir changes it)",
        safe(&receive_dir.display().to_string())
    );
    if interactive {
        eprintln!("pair requests and files from untrusted devices are asked here; Ctrl-C stops");
    } else {
        eprintln!("Ctrl-C stops");
    }
}

/// Prints each transfer the foreground node runs, inbound or outbound: a line
/// when it starts and when it ends, and on a terminal a progress line while
/// it is the only one moving.
async fn report_activity(svc: Arc<AgentService>) {
    let mut rx = svc.registry().subscribe();
    let progress = std::io::stderr().is_terminal();
    let mut done: std::collections::HashSet<String> = svc
        .registry()
        .list(None, None)
        .into_iter()
        .filter(|r| r.status.is_terminal())
        .map(|r| r.id)
        .collect();
    // Moving transfers: when bytes started to flow, for the time and speed.
    let mut moving: std::collections::HashMap<String, std::time::Instant> = Default::default();
    let mut announced = std::collections::HashSet::new();
    let mut drawn_at = std::time::Instant::now();
    while rx.changed().await.is_ok() {
        let list = svc.registry().list(None, None);
        for r in &list {
            if r.status.is_terminal() {
                if done.insert(r.id.clone()) {
                    let began = moving.remove(&r.id);
                    crate::prompt::say(&activity_line(r, began));
                }
            } else if r.status == TransferStatus::Transferring && !r.message {
                let since = *moving
                    .entry(r.id.clone())
                    .or_insert_with(std::time::Instant::now);
                // File names arrive a moment after a trusted send starts.
                let named = !r.file_names.is_empty() || since.elapsed() >= Duration::from_secs(1);
                if named && announced.insert(r.id.clone()) {
                    crate::prompt::say(&start_line(r));
                }
            }
        }
        // Progress, at most a few times a second.
        let live: Vec<&TransferRecord> = list
            .iter()
            .filter(|r| announced.contains(&r.id) && !r.status.is_terminal())
            .collect();
        if progress && drawn_at.elapsed() >= Duration::from_millis(250) {
            drawn_at = std::time::Instant::now();
            match live.as_slice() {
                [r] if r.total_bytes > 0 => {
                    let secs = moving[&r.id].elapsed().as_secs_f64();
                    let pct = (r.bytes_done.min(r.total_bytes) as f64 / r.total_bytes as f64
                        * 100.0) as u32;
                    let mut line = format!(
                        "  {pct}%  {} / {}",
                        format_bytes(r.bytes_done),
                        format_bytes(r.total_bytes)
                    );
                    if secs >= 1.0 {
                        let rate = (r.bytes_done as f64 / secs) as u64;
                        line.push_str(&format!("  {}/s", format_bytes(rate)));
                    }
                    crate::prompt::draw_status(&line);
                }
                [] => crate::prompt::clear_status(),
                _ => crate::prompt::draw_status(&format!("  {} transfers running", live.len())),
            }
        }
    }
}

/// `receiving report.pdf (2.0 MB) from mac` and the like.
fn start_line(r: &TransferRecord) -> String {
    let peer = safe(&peer_name(r));
    let what = what_line(r);
    match (r.direction, r.kind) {
        (Direction::Inbound, TransferKind::Paired) => format!("receiving {what} from {peer}"),
        (Direction::Inbound, TransferKind::Ticket) => format!("receiving {what} from a ticket"),
        (Direction::Outbound, TransferKind::Paired) => format!("sending {what} to {peer}"),
        (Direction::Outbound, TransferKind::Ticket) => format!("ticket for {what}: downloading"),
    }
}

/// `report.pdf (2.0 MB)`, or `3 items (…)`.
fn what_line(r: &TransferRecord) -> String {
    let mut what = match r.file_names.as_slice() {
        [] => "files".to_string(),
        [one] => safe(one),
        names => format!("{} items", names.len()),
    };
    if r.total_bytes > 0 {
        what.push_str(&format!(" ({})", format_bytes(r.total_bytes)));
    }
    what
}

/// `received report.pdf (2.0 MB) from mac in 3 s, 700.0 KB/s: /path/report.pdf`
/// and the like. `began`: when its bytes started to move, if seen.
fn activity_line(r: &TransferRecord, began: Option<std::time::Instant>) -> String {
    let peer = safe(&peer_name(r));
    if r.message {
        return match r.direction {
            Direction::Inbound => format!("message from {peer} (`dashbeam msg list`)"),
            Direction::Outbound => format!("message to {peer}: {}", status_str(r.status)),
        };
    }
    let what = what_line(r);
    let status = status_str(r.status);
    let mut line = match (r.direction, r.kind) {
        (Direction::Inbound, TransferKind::Paired) => format!("{status} {what} from {peer}"),
        (Direction::Inbound, TransferKind::Ticket) => format!("{status} {what} from a ticket"),
        (Direction::Outbound, TransferKind::Paired) => format!("{what} to {peer}: {status}"),
        (Direction::Outbound, TransferKind::Ticket) => format!("ticket for {what}: {status}"),
    };
    let ok = matches!(
        r.status,
        TransferStatus::Received | TransferStatus::Delivered
    );
    if let Some(secs) = began
        .map(|b| b.elapsed().as_secs_f64())
        .filter(|s| ok && *s >= 1.0)
    {
        line.push_str(&format!(" in {}", format_duration(secs.round() as u64)));
        if r.total_bytes > 0 {
            let rate = (r.total_bytes as f64 / secs) as u64;
            line.push_str(&format!(", {}/s", format_bytes(rate)));
        }
    }
    if let [path] = r.saved_paths.as_slice() {
        line.push_str(&format!(": {}", safe(&path.display().to_string())));
    } else if let Some(first) = r.saved_paths.first().and_then(|p| p.parent()) {
        line.push_str(&format!(": {}", safe(&first.display().to_string())));
    }
    if let Some(e) = &r.error {
        line.push_str(&format!(" ({})", safe(e)));
    }
    line
}

async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        async fn on(kind: SignalKind) {
            match signal(kind) {
                Ok(mut s) => {
                    s.recv().await;
                }
                Err(_) => std::future::pending::<()>().await,
            }
        }
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = on(SignalKind::terminate()) => {}
            _ = on(SignalKind::hangup()) => {}
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_break, ctrl_close, ctrl_shutdown};
        let mut brk = ctrl_break().ok();
        let mut close = ctrl_close().ok();
        let mut shut = ctrl_shutdown().ok();
        // Ctrl-Break, closing the console window, or system shutdown. A branch
        // whose handler failed to register just never fires.
        tokio::select! {
            Ok(()) = tokio::signal::ctrl_c() => {}
            Some(()) = async { brk.as_mut()?.recv().await } => {}
            Some(()) = async { close.as_mut()?.recv().await } => {}
            Some(()) = async { shut.as_mut()?.recv().await } => {}
            else => std::future::pending::<()>().await,
        }
    }
}

/// `up` at a terminal while another node holds the data dir: a background
/// node with nothing running is stopped so this terminal can run it; one
/// started by hand, or busy, is left alone. `None` (said why) leaves it.
async fn take_over(dir: &Path) -> Result<Option<NodeLock>> {
    let mut c = match Client::connect(dir).await {
        Ok(c) => c,
        // Holding the lock without a socket: starting or stopping. Give it a moment.
        Err(e) if ipc::is_not_running(&e) => {
            for _ in 0..40 {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if let Ok(lock) = NodeLock::acquire(dir) {
                    return Ok(Some(lock));
                }
            }
            eprintln!("dashbeam: another node is starting or stopping; try again in a moment");
            return Ok(None);
        }
        Err(e) => return Err(e.context("reach the running node (run `dashbeam stop` first)")),
    };
    let st: StatusInfo = c.call(Request::Status).await?;
    if st.info.started_by == StartedBy::Hand {
        eprintln!(
            "dashbeam: a node is already running in another terminal (pid {}); stop it there or run `dashbeam stop`",
            st.info.pid
        );
        return Ok(None);
    }
    if st.active_transfers > 0 {
        eprintln!(
            "dashbeam: the background node is busy with {} transfer(s); run `dashbeam up` once they finish, or `dashbeam stop` to cancel them",
            st.active_transfers
        );
        return Ok(None);
    }
    drop(c);
    eprintln!("stopping the background node to run it here");
    daemon::stop_node(dir).await?;
    match NodeLock::acquire(dir) {
        Ok(lock) => Ok(Some(lock)),
        // Something auto-started a new one in between.
        Err(e) if e.to_string().contains("already running") => {
            eprintln!(
                "dashbeam: another node started meanwhile; run `dashbeam stop`, then `dashbeam up`"
            );
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

pub(super) async fn stop(dir: &Path) -> Result<i32> {
    if !daemon::stop_node(dir).await? {
        eprintln!(
            "no dashbeam node is running{}",
            agent::paths::for_custom_dir(dir)
        );
        return Ok(0);
    }
    println!("stopped");
    Ok(0)
}

pub(super) async fn status(dir: &Path, json: bool) -> Result<i32> {
    let mut c = match Client::connect(dir).await {
        Ok(c) => c,
        Err(e) if ipc::is_not_running(&e) => {
            eprintln!(
                "no dashbeam node is running{}",
                agent::paths::for_custom_dir(dir)
            );
            return Ok(1);
        }
        Err(e) => return Err(e),
    };
    let st: StatusInfo = c.call(Request::Status).await?;
    emit(json, &st, || {
        let how = match st.info.started_by {
            StartedBy::Hand => "by hand",
            StartedBy::Auto => "automatically",
        };
        println!(
            "running (pid {}, started {how}, up {})",
            st.info.pid,
            format_duration(st.uptime_secs)
        );
        println!("  name       {}", st.info.node.display_name);
        println!(
            "  code       {}",
            short_fingerprint(&st.info.node.endpoint_id)
        );
        if let Some(d) = st.discoverability {
            let who = match d {
                engine::Discoverability::Everyone => "everyone on this network",
                engine::Discoverability::PairedOnly => "paired devices on this network",
                engine::Discoverability::Off => "nobody (hidden from this network)",
            };
            println!("  seen by    {who}");
        }
        if !st.info.build.app_version.is_empty() {
            println!("  version    {}", st.info.build.app_version);
        }
        println!("  data dir   {}", st.info.data_dir.display());
        println!("  receive    {}", st.receive_dir.display());
        println!(
            "  devices    {} paired, {} online",
            st.paired_devices, st.online_devices
        );
        println!(
            "  transfers  {} active, {} pending invite(s)",
            st.active_transfers, st.pending_invites
        );
        println!("  messages   {} unread", st.unread_messages);
        if st.pending_pair_requests > 0 {
            println!(
                "  pairing    {} request(s) waiting; see `dashbeam inbox`",
                st.pending_pair_requests
            );
        }
        if st.info.agent_pairing_allowed {
            println!("  agent pairing ALLOWED (--dangerously-allow-agent-pairing)");
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(direction: Direction, status: TransferStatus) -> TransferRecord {
        serde_json::from_value(serde_json::json!({
            "id": "7b77f42b-dc4c", "seq": 1, "direction": direction, "kind": "paired",
            "peer": {"name": "mac\u{1b}[2K", "endpoint_id": null},
            "file_names": ["report.pdf"], "total_bytes": 2_000_000, "bytes_done": 0,
            "status": status, "created_at_ms": 0, "updated_at_ms": 0, "error": null,
            "saved_paths": [], "ticket": null, "expires_at_ms": null,
        }))
        .unwrap()
    }

    #[test]
    fn activity_lines_name_what_where_and_who() {
        let mut r = record(Direction::Inbound, TransferStatus::Received);
        r.saved_paths = vec![PathBuf::from("/d/report.pdf")];
        assert_eq!(
            activity_line(&r, None),
            "received report.pdf (2.0 MB) from mac[2K: /d/report.pdf"
        );
        let r = record(Direction::Outbound, TransferStatus::Declined);
        assert_eq!(
            activity_line(&r, None),
            "report.pdf (2.0 MB) to mac[2K: declined"
        );
    }
}
