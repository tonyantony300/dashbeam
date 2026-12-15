//! Following a transfer to its end: progress, summary, Ctrl-C, and picking one by id.

use super::output::{format_duration, peer_name, short_id, status_str};
use super::*;

/// Where `receive` / `inbox accept` save: `out` (made absolute and created),
/// else the current folder, as with sendme and croc.
pub(super) fn save_dir(out: Option<PathBuf>) -> Result<PathBuf> {
    let cwd = std::env::current_dir().context("read the current directory")?;
    let Some(out) = out else {
        return Ok(cwd);
    };
    let dir = std::path::absolute(cwd.join(&out))
        .with_context(|| format!("resolve {}", out.display()))?;
    std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    Ok(dir)
}

/// Absolute paths against this process's cwd (never the daemon's); each must exist.
pub(crate) fn absolutize(paths: &[PathBuf]) -> Result<(Vec<PathBuf>, PathBuf)> {
    let cwd = std::env::current_dir().context("read the current directory")?;
    let mut out = Vec::with_capacity(paths.len());
    for p in paths {
        let abs = std::path::absolute(cwd.join(p))
            .with_context(|| format!("resolve path {}", p.display()))?;
        if std::fs::metadata(&abs).is_err() {
            bail!("path not found: {}", abs.display());
        }
        out.push(abs);
    }
    Ok((out, cwd))
}

/// Exit code after Ctrl-C cancels a transfer (128 + SIGINT, as shells report it).
pub(super) const EXIT_INTERRUPTED: i32 = 130;

/// Prints `rec` and returns (`no_wait`), or follows it to the end: status
/// changes, a progress line on a terminal, a summary, and Ctrl-C cancels it.
pub(super) async fn finish_transfer(
    dir: &Path,
    c: &mut Client,
    rec: TransferRecord,
    no_wait: bool,
    json: bool,
    success: TransferStatus,
) -> Result<i32> {
    if no_wait {
        emit(json, &rec, || {
            println!("{} {}", short_id(&rec.id), status_str(rec.status));
            if let Some(e) = &rec.error {
                eprintln!("dashbeam: {}", display_safe_multiline(e));
            }
        })?;
        // Already finished without success (e.g. a bad ticket): say so in the exit code.
        let failed = rec.status.is_terminal() && rec.status != success;
        return Ok(if failed { 1 } else { 0 });
    }
    let mut out = Follow::new(!json && std::io::stderr().is_terminal());
    if !json {
        out.peer_runs_cli = peer_runs_cli(c, &rec).await;
        out.status(&rec);
    }
    let id = rec.id.clone();
    let mut ctrl_c = Interrupts::listen();
    let mut interrupted = false;
    let rec = loop {
        // Short waits, so status and progress show while it runs.
        let wait = c.call::<WaitResult>(Request::WaitTransfer {
            id: id.clone(),
            timeout_secs: 1,
        });
        let w = tokio::select! {
            w = wait => w?,
            () = ctrl_c.next() => {
                if interrupted {
                    out.clear();
                    eprintln!("stopped waiting; check it with `dashbeam transfers`");
                    return Ok(EXIT_INTERRUPTED);
                }
                interrupted = true;
                out.clear();
                eprintln!("cancelling… (Ctrl-C again to stop waiting)");
                // This connection is mid-request; cancel on a fresh one.
                let mut cancel = node(dir).await?;
                if let Err(e) = cancel
                    .call::<TransferRecord>(Request::CancelTransfer { id: id.clone() })
                    .await
                {
                    eprintln!("dashbeam: {e:#}");
                }
                continue;
            }
        };
        if !w.still_running {
            break w.record;
        }
        if !json {
            out.update(&w.record);
        }
    };
    out.clear();
    emit(json, &rec, || {
        if rec.status == success {
            eprintln!("{}", out.summary(&rec));
        } else if rec.kind == TransferKind::Ticket
            && rec.direction == Direction::Outbound
            && rec.status == TransferStatus::Cancelled
        {
            eprintln!("ticket revoked");
        } else {
            match &rec.error {
                Some(e) => eprintln!("{}: {}", status_str(rec.status), display_safe_multiline(e)),
                None => eprintln!("{}", status_str(rec.status)),
            }
        }
        // Paths on stdout, so `dashbeam receive … | xargs open` works.
        for p in &rec.saved_paths {
            println!("{}", safe(&p.display().to_string()));
        }
    })?;
    Ok(if rec.status == success {
        0
    } else if interrupted && rec.status == TransferStatus::Cancelled {
        EXIT_INTERRUPTED
    } else {
        1
    })
}

/// Whether the device `rec` goes to is another `dashbeam` (so the hint names
/// `dashbeam receive`) rather than an app; `None` when unknown.
async fn peer_runs_cli(c: &mut Client, rec: &TransferRecord) -> Option<bool> {
    if rec.direction != Direction::Outbound || rec.kind != TransferKind::Paired {
        return None;
    }
    let id = rec.peer.as_ref()?.endpoint_id.clone()?;
    let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await.ok()?;
    let d = devices
        .iter()
        .find(|d| d.endpoint_id.eq_ignore_ascii_case(&id))?;
    Some(agent::service::is_cli_device_type(&d.device_type))
}

/// What `finish_transfer` shows on stderr while it waits.
struct Follow {
    /// Draw a progress line (stderr is a terminal).
    progress: bool,
    shown: Option<TransferStatus>,
    /// Width of the progress line on screen, so it can be cleared.
    drawn: usize,
    /// Last `(bytes_done, when)`, for the speed.
    last: Option<(u64, std::time::Instant)>,
    speed: f64,
    /// When following began, and when bytes started to move.
    began: std::time::Instant,
    moving: Option<std::time::Instant>,
    peer_runs_cli: Option<bool>,
}

impl Follow {
    fn new(progress: bool) -> Self {
        Self {
            progress,
            shown: None,
            drawn: 0,
            last: None,
            speed: 0.0,
            began: std::time::Instant::now(),
            moving: None,
            peer_runs_cli: None,
        }
    }

    fn update(&mut self, rec: &TransferRecord) {
        if self.shown != Some(rec.status) {
            self.clear();
            self.status(rec);
        }
        if self.progress && rec.status == TransferStatus::Transferring && rec.total_bytes > 0 {
            self.draw(rec.bytes_done, rec.total_bytes);
        }
    }

    /// One line per status change, with a hint where waiting can take long.
    fn status(&mut self, rec: &TransferRecord) {
        self.shown = Some(rec.status);
        if rec.status == TransferStatus::Transferring {
            self.moving.get_or_insert_with(std::time::Instant::now);
        }
        let peer = safe(&peer_name(rec));
        match rec.status {
            // Over in a moment; the next status says more.
            TransferStatus::Queued | TransferStatus::Starting => {}
            TransferStatus::WaitingForDevice => {
                let left = rec
                    .expires_at_ms
                    .map(|t| t.saturating_sub(engine::unix_now_ms()) / 1000)
                    .map(|s| format!(" for up to {}", format_duration(s)))
                    .unwrap_or_default();
                eprintln!(
                    "{peer} is offline; waiting{left} (Ctrl-C cancels, or rerun with --no-wait to leave it queued)"
                );
            }
            TransferStatus::WaitingForAccept => {
                eprintln!("waiting for {peer} to accept (Ctrl-C cancels)");
                match self.peer_runs_cli {
                    Some(true) => eprintln!("on {peer}, run: dashbeam receive"),
                    Some(false) => eprintln!("on {peer}, accept it in the app"),
                    None => {}
                }
            }
            TransferStatus::WaitingForDownload => {
                eprintln!("waiting for it to be downloaded (Ctrl-C revokes the ticket)");
            }
            // The progress line says it.
            TransferStatus::Transferring if self.progress => {}
            s => match &rec.error {
                Some(e) => eprintln!("{}: {}", status_str(s), display_safe_multiline(e)),
                None => eprintln!("{}", status_str(s)),
            },
        }
    }

    /// `sent report.pdf (2.1 MB) to windows in 3 s, 700.0 KB/s` and the like.
    fn summary(&self, rec: &TransferRecord) -> String {
        let peer = safe(&peer_name(rec));
        if rec.message {
            return format!("delivered to {peer}");
        }
        let what = match rec.file_names.as_slice() {
            [one] => safe(one),
            names => format!("{} items", names.len()),
        };
        let mut line = match (rec.direction, rec.kind) {
            (Direction::Outbound, TransferKind::Paired) => format!("sent {what} to {peer}"),
            (Direction::Outbound, TransferKind::Ticket) => format!("{what} was downloaded"),
            (Direction::Inbound, TransferKind::Paired) => format!("received {what} from {peer}"),
            (Direction::Inbound, TransferKind::Ticket) => format!("received {what}"),
        };
        if rec.total_bytes > 0 {
            line.push_str(&format!(" ({})", format_bytes(rec.total_bytes)));
        }
        let secs = self.moving.unwrap_or(self.began).elapsed().as_secs_f64();
        if secs >= 1.0 {
            line.push_str(&format!(" in {}", format_duration(secs.round() as u64)));
            if rec.total_bytes > 0 {
                let rate = (rec.total_bytes as f64 / secs) as u64;
                line.push_str(&format!(", {}/s", format_bytes(rate)));
            }
        }
        line
    }

    fn draw(&mut self, done: u64, total: u64) {
        let now = std::time::Instant::now();
        if let Some((bytes, at)) = self.last {
            let secs = now.duration_since(at).as_secs_f64();
            if secs > 0.0 && done >= bytes {
                let rate = (done - bytes) as f64 / secs;
                // Smoothed, so one slow poll doesn't make it jump.
                self.speed = if self.speed == 0.0 {
                    rate
                } else {
                    0.7 * self.speed + 0.3 * rate
                };
            }
        }
        self.last = Some((done, now));
        let pct = (done.min(total) as f64 / total as f64 * 100.0) as u32;
        let mut line = format!(
            "transferring {pct}%  {} / {}",
            format_bytes(done),
            format_bytes(total)
        );
        if self.speed > 0.0 {
            line.push_str(&format!("  {}/s", format_bytes(self.speed as u64)));
        }
        // `\r` and padding instead of escape codes, so old Windows consoles work too.
        let pad = self.drawn.saturating_sub(line.chars().count());
        eprint!("\r{line}{}", " ".repeat(pad));
        self.drawn = line.chars().count();
    }

    fn clear(&mut self) {
        if self.drawn > 0 {
            eprint!("\r{}\r", " ".repeat(self.drawn));
            self.drawn = 0;
        }
    }
}

/// Ctrl-C presses, caught by one long-lived listener so none is missed
/// between polls. Dropping it stops listening.
pub(super) struct Interrupts {
    rx: tokio::sync::mpsc::UnboundedReceiver<()>,
    task: tokio::task::JoinHandle<()>,
}

impl Interrupts {
    pub(super) fn listen() -> Self {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            while tokio::signal::ctrl_c().await.is_ok() {
                if tx.send(()).is_err() {
                    break;
                }
            }
        });
        Self { rx, task }
    }

    /// The next press (never returns if the listener failed).
    pub(super) async fn next(&mut self) {
        if self.rx.recv().await.is_none() {
            std::future::pending::<()>().await;
        }
    }
}

impl Drop for Interrupts {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// The one candidate `query` names: an exact id, else a unique id prefix.
pub(super) fn pick_by_id<'a, T>(
    items: &'a [T],
    id: impl Fn(&T) -> &str,
    query: &str,
) -> Result<Option<&'a T>, Vec<&'a T>> {
    let q = query.trim().to_lowercase();
    if let Some(exact) = items.iter().find(|t| id(t).eq_ignore_ascii_case(&q)) {
        return Ok(Some(exact));
    }
    let hits: Vec<&T> = items
        .iter()
        .filter(|t| !q.is_empty() && id(t).to_lowercase().starts_with(&q))
        .collect();
    match hits.len() {
        0 => Ok(None),
        1 => Ok(Some(hits[0])),
        _ => Err(hits),
    }
}

/// A transfer id from a full id or a unique prefix. Several matches resolve
/// to the only one still running, if exactly one is.
pub(super) async fn resolve_transfer(c: &mut Client, query: &str) -> Result<String> {
    let list: Vec<TransferRecord> = c
        .call(Request::ListTransfers {
            after_seq: None,
            direction: None,
        })
        .await?;
    match pick_by_id(&list, |r| r.id.as_str(), query) {
        Ok(Some(r)) => Ok(r.id.clone()),
        // Unknown here may still be known to the node; let it answer.
        Ok(None) => Ok(query.trim().to_string()),
        Err(hits) => {
            let live: Vec<_> = hits.iter().filter(|r| !r.status.is_terminal()).collect();
            if let [one] = live.as_slice() {
                return Ok(one.id.clone());
            }
            let ids: Vec<_> = hits.iter().map(|r| r.id.as_str()).collect();
            bail!("{query:?} matches several transfers: {}", ids.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_resolve_from_a_unique_prefix() {
        let ids = ["7b77f42b-dc4c", "7b70aaaa-0000", "45f1d317-9f33"];
        let pick = |q: &str| pick_by_id(&ids, |s| s, q);
        assert_eq!(pick("45f1").unwrap(), Some(&"45f1d317-9f33"));
        assert_eq!(pick("7B77F42B-DC4C").unwrap(), Some(&"7b77f42b-dc4c"));
        assert_eq!(pick("nope").unwrap(), None);
        assert_eq!(pick("7b7").unwrap_err().len(), 2);
        assert_eq!(pick("").unwrap(), None);
        assert_eq!(short_id("7b77f42b-dc4c"), "7b77f42b");
        assert_eq!(short_id("abc"), "abc");
    }

    #[test]
    fn save_dir_creates_out_and_defaults_to_cwd() {
        assert_eq!(save_dir(None).unwrap(), std::env::current_dir().unwrap());
        let base = tempfile::tempdir().unwrap();
        let out = base.path().join("new/inbox");
        assert_eq!(save_dir(Some(out.clone())).unwrap(), out);
        assert!(out.is_dir());
    }
}
