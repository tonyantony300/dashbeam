//! `dashbeam` subcommands. Everything but `up` is a socket client.

use crate::daemon::{self, EXIT_ALREADY_RUNNING};
use crate::ipc::{self, Client, Request, StartedBy, StatusInfo, WaitResult};
use crate::prompt::{
    display_safe as safe, display_safe_multiline, format_bytes, short_fingerprint, TtyApprover,
};
use agent::approver::{Approver, DenyAll};
use agent::config::AgentConfig;
use agent::inbound::PendingInvite;
use agent::lock::NodeLock;
use agent::messages::Message;
use agent::pairing::{PairNearbyResult, PairOutcome, PairRequest, PairRequests, PairTarget};
use agent::registry::{Direction, TransferKind, TransferRecord, TransferStatus};
use agent::{AgentOptions, AgentService};
use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand, ValueEnum};
use engine::{DeviceInfo, PairedDeviceInfo};
use serde::Serialize;
use serde_json::Value;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// How long a freshly started node listens before `nearby` lists devices,
/// at most, and at least once something answered.
const NEARBY_SCAN_SECS: u64 = 4;
const NEARBY_SCAN_MIN: Duration = Duration::from_millis(1500);

/// A node that just started hasn't heard from the network yet: wait until a
/// device has answered (and a moment more), or [`NEARBY_SCAN_SECS`] in all.
/// An older node keeps a live list, so it answers at once.
async fn scan_if_just_started(c: &mut Client, json: bool) -> Result<()> {
    let st: StatusInfo = c.call(Request::Status).await?;
    if st.uptime_secs >= NEARBY_SCAN_SECS {
        return Ok(());
    }
    if !json && std::io::stderr().is_terminal() {
        eprintln!("looking for devices on this network…");
    }
    let start = tokio::time::Instant::now();
    let deadline = start + Duration::from_secs(NEARBY_SCAN_SECS - st.uptime_secs);
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let nearby: Vec<Value> = c.call(Request::ListNearby).await?;
        let here: Vec<String> = c.call(Request::ListPairedNearby).await?;
        let named = nearby.iter().any(|d| d["displayName"].is_string());
        if (named || !here.is_empty()) && start.elapsed() >= NEARBY_SCAN_MIN {
            break;
        }
    }
    Ok(())
}

/// Default lifetime of the code `dashbeam pair` shows.
const DEFAULT_PAIR_HOST_TTL: u64 = 300;

#[derive(Debug, Parser)]
#[command(
    name = "dashbeam",
    version,
    about = "DashBeam for the terminal and AI agents: send files and messages between your devices"
)]
pub struct Cli {
    /// Data dir (identity, config, socket). Default: $DASHBEAM_DATA_DIR, then
    /// the OS data dir's `dashbeam-cli`.
    #[arg(long, global = true, value_name = "DIR")]
    pub data_dir: Option<PathBuf>,
    /// Print raw JSON.
    #[arg(long, global = true)]
    pub json: bool,
    #[command(subcommand)]
    pub command: Cmd,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Send files or folders to a paired device.
    Send {
        device: String,
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Return once queued instead of waiting for the result.
        #[arg(long)]
        no_wait: bool,
        /// Waiting is the default; kept so `--wait` still works.
        #[arg(long, hide = true, conflicts_with = "no_wait")]
        wait: bool,
    },
    /// Receive a ticket or link, or the next send from a paired device.
    ///
    /// Saves into the current folder (or `--out`). With no ticket it waits for
    /// a paired device to send and asks before accepting.
    Receive {
        #[arg(value_name = "TICKET|LINK")]
        ticket: Option<String>,
        /// Folder to save into (default: the current folder).
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Accept the next send without asking (needed off a terminal).
        #[arg(short, long, conflicts_with = "ticket")]
        yes: bool,
        /// Return once queued instead of waiting for the result.
        #[arg(long)]
        no_wait: bool,
        /// Waiting is the default; kept so `--wait` still works.
        #[arg(long, hide = true, conflicts_with = "no_wait")]
        wait: bool,
    },
    /// Share files with anyone through a one-time link and ticket.
    ///
    /// Prints a browser link (no install needed) and a ticket for `dashbeam
    /// receive` or sendme, then waits until it is downloaded.
    Share {
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Ticket lifetime in seconds (default: config `ticket_ttl_secs`).
        #[arg(long, value_name = "S")]
        ttl: Option<u64>,
        /// Print the ticket and return instead of waiting for the download.
        #[arg(long)]
        no_wait: bool,
        /// Also show the browser link as a QR code, for a phone's camera.
        #[arg(long)]
        qr: bool,
    },
    /// Invites and pair requests waiting for an answer.
    Inbox {
        #[command(subcommand)]
        action: Option<InboxAction>,
    },
    /// Pair with a nearby device, or by code (alone, it shows a code).
    Pair(PairArgs),
    /// List devices on this network.
    Nearby,
    /// List paired devices.
    Devices,
    /// Receive files from a paired device without asking.
    Trust { device: String },
    /// Ask before receiving files from a paired device.
    Untrust { device: String },
    /// Unpair a device.
    Forget { device: String },
    /// Text messages with paired devices.
    #[command(visible_alias = "message")]
    Msg {
        #[command(subcommand)]
        action: MsgAction,
    },
    /// List recent transfers.
    Transfers {
        #[arg(long, value_enum)]
        direction: Option<DirectionArg>,
    },
    /// Cancel a queued or running transfer (its id, or the start of it).
    Cancel { transfer_id: String },
    /// Rename this device.
    Name { name: String },
    /// Print this device's full endpoint id.
    Id,
    /// Show the running node: name, verification code, who sees it, counts.
    Status,
    /// Run the node in this terminal: answer pair requests, see transfers.
    Up(UpArgs),
    /// Stop the running node.
    Stop,
    /// Serve MCP over stdio for AI agents (auto-starts the node).
    Mcp,
    /// Print a shell completion script, e.g. `dashbeam completions zsh`.
    Completions { shell: clap_complete::Shell },
}

#[derive(Debug, Args)]
pub struct UpArgs {
    /// Display name (overrides config `name`).
    #[arg(long, value_name = "N")]
    pub name: Option<String>,
    /// Be visible by name on the local network for this run, whatever
    /// config.toml's `discoverability` says (the default is already `everyone`).
    #[arg(long)]
    pub discoverable: bool,
    /// Let agents (MCP) send nearby pair requests, trust or untrust paired
    /// devices, and accept pending invites from unpaired nearby devices
    /// (which pairs them). Nothing is accepted automatically; incoming pair
    /// requests still need `pairing.authorized` or a terminal yes. Never a
    /// config key.
    #[arg(long)]
    pub dangerously_allow_agent_pairing: bool,
    /// Save files accepted here, and trusted devices' sends, under
    /// DIR/<sender>/ for this run (default: config `receive_dir`).
    #[arg(long, value_name = "DIR")]
    pub receive_dir: Option<PathBuf>,
    /// Also print the node's log lines (`RUST_LOG` picks them in detail).
    #[arg(short, long)]
    pub verbose: bool,
    /// Started by a client's auto-start; logs go to the data dir's node.log.
    #[arg(long, hide = true)]
    pub background: bool,
}

#[derive(Debug, Args)]
pub struct PairArgs {
    /// A pairing code to join, or a nearby device to ask. Leave it out to
    /// show a code for the other device.
    #[arg(value_name = "CODE|DEVICE")]
    pub target: Option<String>,
    /// How long the code stays valid, in seconds.
    #[arg(long, value_name = "S", conflicts_with_all = ["target", "join"])]
    pub ttl: Option<u64>,
    /// Same as leaving CODE|DEVICE out.
    #[arg(long, hide = true, conflicts_with_all = ["target", "join"])]
    pub host: bool,
    /// Same as passing the code as CODE|DEVICE.
    #[arg(long, hide = true, value_name = "CODE", conflicts_with = "target")]
    pub join: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum InboxAction {
    /// Accept a pending invite and download it into the current folder (or
    /// `--out`), waiting until it finishes. INVITE is its id
    /// (or the start of it) or the sender's name; optional when only one waits.
    Accept {
        invite: Option<String>,
        /// Folder to save into (default: the current folder).
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Return once accepted instead of waiting for the download.
        #[arg(long)]
        no_wait: bool,
    },
    /// Decline a pending invite (INVITE as for `accept`).
    Decline { invite: Option<String> },
}

#[derive(Debug, Subcommand)]
pub enum MsgAction {
    /// Send a text message to a paired device.
    Send {
        device: String,
        /// The message; several words are joined with spaces.
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
        /// Return once queued instead of waiting for the result.
        #[arg(long)]
        no_wait: bool,
        /// Waiting is the default; kept so `--wait` still works.
        #[arg(long, hide = true, conflicts_with = "no_wait")]
        wait: bool,
    },
    /// Wait for unread messages and print them (each is handed out once).
    Wait {
        /// Seconds to wait (max 120).
        #[arg(long, value_name = "S", default_value_t = 60)]
        timeout: u64,
    },
    /// List recent messages, sent and received.
    List,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum DirectionArg {
    In,
    Out,
}

/// Runs the parsed command; returns the process exit code.
pub async fn run(cli: Cli, iroh_secret_was_set: bool) -> Result<i32> {
    let json = cli.json;
    // Validate send/share paths before touching the node, so a typo fails fast.
    let local_paths = match &cli.command {
        Cmd::Send { paths, .. } | Cmd::Share { paths, .. } => Some(absolutize(paths)?),
        _ => None,
    };
    if let Cmd::Completions { shell } = cli.command {
        use clap::CommandFactory;
        clap_complete::generate(
            shell,
            &mut Cli::command(),
            "dashbeam",
            &mut std::io::stdout(),
        );
        return Ok(0);
    }
    let dir = agent::paths::resolve_data_dir(cli.data_dir)?;
    match cli.command {
        Cmd::Completions { .. } => unreachable!("handled above"),
        Cmd::Up(args) => up(&dir, args, iroh_secret_was_set).await,
        Cmd::Stop => stop(&dir).await,
        Cmd::Status => status(&dir, json).await,
        Cmd::Name { name } => {
            let me: DeviceInfo = node(&dir).await?.call(Request::Rename { name }).await?;
            if let Some(cfg) = config_name(&dir) {
                eprintln!(
                    "dashbeam: warning: config.toml sets name = \"{}\", which replaces this name the next time the node starts",
                    safe(&cfg)
                );
            }
            emit(json, &me, || println!("{}", me.display_name))
        }
        Cmd::Id => {
            let me: DeviceInfo = node(&dir).await?.call(Request::Identity).await?;
            emit(json, &me, || println!("{}", me.endpoint_id))
        }
        Cmd::Devices => {
            let devices: Vec<PairedDeviceInfo> =
                node(&dir).await?.call(Request::ListDevices).await?;
            emit(json, &devices, || print_devices(&devices))
        }
        Cmd::Nearby => {
            let mut c = node(&dir).await?;
            scan_if_just_started(&mut c, json).await?;
            let nearby: Vec<Value> = c.call(Request::ListNearby).await?;
            let waiting = c.call::<PairRequests>(Request::ListPairRequests).await?;
            let here: Vec<String> = c.call(Request::ListPairedNearby).await?;
            let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
            let paired: Vec<&PairedDeviceInfo> = devices
                .iter()
                .filter(|d| {
                    d.pairing_status.is_active()
                        && here
                            .iter()
                            .any(|id| id.eq_ignore_ascii_case(&d.endpoint_id))
                })
                .collect();
            emit(json, &nearby, || print_nearby(&nearby, &waiting, &paired))
        }
        Cmd::Pair(args) => pair(&dir, args, json).await,
        Cmd::Trust { device } => trust(&dir, device, true, json).await,
        Cmd::Untrust { device } => trust(&dir, device, false, json).await,
        Cmd::Forget { device } => {
            let _: Value = node(&dir)
                .await?
                .call(Request::Forget {
                    device: device.clone(),
                })
                .await?;
            emit(json, &Value::Null, || println!("forgot {device}"))
        }
        Cmd::Send {
            device, no_wait, ..
        } => {
            let (paths, cwd) = local_paths.expect("validated above");
            let mut c = node(&dir).await?;
            let rec: TransferRecord = c
                .call(Request::SendToDevice {
                    device,
                    paths,
                    cwd,
                    mcp: false,
                })
                .await?;
            finish_transfer(&dir, &mut c, rec, no_wait, json, TransferStatus::Delivered).await
        }
        Cmd::Share {
            ttl, no_wait, qr, ..
        } => {
            let (paths, cwd) = local_paths.expect("validated above");
            let rec: TransferRecord = node(&dir)
                .await?
                .call(Request::ShareTicket {
                    paths,
                    cwd,
                    ttl_secs: ttl,
                    mcp: false,
                })
                .await?;
            // No ticket means the share was cancelled while it started.
            let Some(ticket) = rec.ticket.as_deref() else {
                emit(json, &rec, || {
                    eprintln!("dashbeam: share {} {}", rec.id, status_str(rec.status))
                })?;
                return Ok(1);
            };
            emit(json, &rec, || print_share(&rec, ticket, qr))?;
            if no_wait {
                return Ok(0);
            }
            let mut c = node(&dir).await?;
            finish_transfer(&dir, &mut c, rec, false, json, TransferStatus::Delivered).await
        }
        Cmd::Receive {
            ticket: None,
            out,
            yes,
            no_wait,
            ..
        } => receive_next(&dir, out, yes, no_wait, json).await,
        Cmd::Receive {
            ticket: Some(ticket),
            out,
            no_wait,
            ..
        } => {
            let save_to = save_dir(out)?;
            let mut c = node(&dir).await?;
            let rec: TransferRecord = c
                .call(Request::ReceiveTicket {
                    ticket: ticket_from_arg(&ticket),
                    dir: Some(save_to),
                })
                .await?;
            finish_transfer(&dir, &mut c, rec, no_wait, json, TransferStatus::Received).await
        }
        Cmd::Transfers { direction } => {
            let direction = direction.map(|d| match d {
                DirectionArg::In => Direction::Inbound,
                DirectionArg::Out => Direction::Outbound,
            });
            let list: Vec<TransferRecord> = node(&dir)
                .await?
                .call(Request::ListTransfers {
                    after_seq: None,
                    direction,
                })
                .await?;
            emit(json, &list, || print_transfers(&list))
        }
        Cmd::Inbox { action } => inbox(&dir, action, json).await,
        Cmd::Msg { action } => msg(&dir, action, json).await,
        Cmd::Mcp => {
            // stdout carries the protocol; logs go to stderr.
            init_tracing(true, false);
            crate::mcp::serve_stdio(&dir).await?;
            Ok(0)
        }
        Cmd::Cancel { transfer_id } => {
            let mut c = node(&dir).await?;
            let id = resolve_transfer(&mut c, &transfer_id).await?;
            let rec: TransferRecord = c.call(Request::CancelTransfer { id }).await?;
            emit(json, &rec, || {
                println!("{} {}", rec.id, status_str(rec.status))
            })
        }
    }
}

async fn node(dir: &Path) -> Result<Client> {
    daemon::ensure_node(dir).await
}

fn emit<T: Serialize>(json: bool, value: &T, human: impl FnOnce()) -> Result<i32> {
    if json {
        println!("{}", serde_json::to_string_pretty(value)?);
    } else {
        human();
    }
    Ok(0)
}

/// The `name` config.toml sets, if any; it wins over `dashbeam name` on next start.
fn config_name(dir: &Path) -> Option<String> {
    AgentConfig::load(dir)
        .ok()?
        .name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
}

/// The web app's receive page: `?ticket=` opens a ticket in any browser.
const WEB_RECEIVE_URL: &str = "https://app.dashbeam.net/receive";

/// The browser link for `ticket`, as the apps build it.
pub(crate) fn receive_link(ticket: &str) -> String {
    url::Url::parse_with_params(WEB_RECEIVE_URL, [("ticket", ticket)])
        .map(String::from)
        .unwrap_or_else(|_| format!("{WEB_RECEIVE_URL}?ticket={ticket}"))
}

/// A ticket from what `receive` was given: the ticket itself, or a receive
/// link (also inside a pasted message), as the apps accept.
pub(crate) fn ticket_from_arg(arg: &str) -> String {
    let from_url = |s: &str| {
        let u = url::Url::parse(s).ok()?;
        if !matches!(u.scheme(), "http" | "https") || u.path() != "/receive" {
            return None;
        }
        let (_, t) = u.query_pairs().find(|(k, _)| k == "ticket")?;
        Some(t.trim().to_string()).filter(|t| !t.is_empty())
    };
    let arg = arg.trim();
    from_url(arg)
        .or_else(|| {
            arg.split_whitespace()
                .filter(|w| w.starts_with("http://") || w.starts_with("https://"))
                .find_map(from_url)
        })
        .unwrap_or_else(|| arg.to_string())
}

/// `share`'s human output: what and for how long on stderr, the browser
/// link, and the ticket alone on stdout (so `$(dashbeam share …)` captures it).
fn print_share(rec: &TransferRecord, ticket: &str, qr: bool) {
    let mut what = match rec.file_names.as_slice() {
        [one] => safe(one),
        names => format!("{} items", names.len()),
    };
    if rec.total_bytes > 0 {
        what.push_str(&format!(" ({})", format_bytes(rec.total_bytes)));
    }
    let valid = rec
        .expires_at_ms
        .map(|exp| exp.saturating_sub(engine::unix_now_ms()) / 1000)
        .map(|secs| format!(", valid for {}", format_duration(secs)))
        .unwrap_or_default();
    let link = receive_link(ticket);
    eprintln!("one-time ticket for {what}{valid}; anyone holding it can download it once");
    eprintln!("in a browser (no install): {link}");
    if qr {
        match crate::prompt::qr_text(&link) {
            Some(code) => {
                let lines = code.lines().count();
                eprintln!("{code}");
                if crate::prompt::terminal_rows().is_some_and(|rows| rows < lines + 4) {
                    eprintln!(
                        "(the code is {lines} lines tall: if it doesn't fit, make the window taller or zoom out, then scan)"
                    );
                }
            }
            None => eprintln!("dashbeam: the link is too long for a QR code"),
        }
    }
    if std::io::stdout().is_terminal() {
        eprint!("with dashbeam or sendme: dashbeam receive ");
    } else {
        eprintln!("with dashbeam or sendme: dashbeam receive <the ticket on stdout>");
    }
    println!("{ticket}");
}

/// Where `receive` / `inbox accept` save: `out` (made absolute and created),
/// else the current folder, as with sendme and croc.
fn save_dir(out: Option<PathBuf>) -> Result<PathBuf> {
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

fn status_str(s: TransferStatus) -> String {
    serde_json::to_value(s)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_else(|| format!("{s:?}"))
}

/// Exit code after Ctrl-C cancels a transfer (128 + SIGINT, as shells report it).
const EXIT_INTERRUPTED: i32 = 130;

/// Prints `rec` and returns (`no_wait`), or follows it to the end: status
/// changes, a progress line on a terminal, a summary, and Ctrl-C cancels it.
async fn finish_transfer(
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

/// The other side's name as the record has it.
fn peer_name(rec: &TransferRecord) -> String {
    rec.peer
        .as_ref()
        .and_then(|p| p.name.clone())
        .unwrap_or_else(|| "the device".into())
}

/// Ctrl-C presses, caught by one long-lived listener so none is missed
/// between polls. Dropping it stops listening.
struct Interrupts {
    rx: tokio::sync::mpsc::UnboundedReceiver<()>,
    task: tokio::task::JoinHandle<()>,
}

impl Interrupts {
    fn listen() -> Self {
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
    async fn next(&mut self) {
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

/// Ids as the tables show them; any unique prefix resolves back.
fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

/// The one candidate `query` names: an exact id, else a unique id prefix.
fn pick_by_id<'a, T>(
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
async fn resolve_transfer(c: &mut Client, query: &str) -> Result<String> {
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

/// A pending invite from its id or a unique id prefix, or from a paired
/// device's name as stored here; with no query, the only pending invite if it
/// is from a paired device. An unpaired (nearby) sender picks its own name,
/// and accepting it pairs it, so it is only ever chosen by id.
/// Returns the invite id and a "name (fingerprint)" label for the caller to show.
async fn resolve_invite(c: &mut Client, query: Option<&str>) -> Result<(String, String)> {
    let pending: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
    let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
    // Our own name for a paired sender; `None` for an unpaired one.
    let paired_name = |p: &PendingInvite| {
        devices
            .iter()
            .find(|d| {
                d.pairing_status.is_active() && d.endpoint_id.eq_ignore_ascii_case(&p.endpoint_id)
            })
            .map(|d| d.display_name.clone())
    };
    let label = |p: &PendingInvite| {
        let name = match paired_name(p) {
            Some(n) => safe(&n),
            None => format!("unpaired device calling itself {}", safe(&p.sender_name)),
        };
        format!("{name} ({})", short_fingerprint(&p.endpoint_id))
    };
    let list = |ps: &[&PendingInvite]| {
        ps.iter()
            .map(|p| format!("  {}  {}", short_id(&p.invite_id), label(p)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let found = |p: &PendingInvite| (p.invite_id.clone(), label(p));
    let Some(q) = query else {
        return match pending.as_slice() {
            [] => bail!("no pending invites"),
            [one] if paired_name(one).is_some() => Ok(found(one)),
            [one] => bail!(
                "the pending invite is from an unpaired device; name it by id:\n{}",
                list(&[one])
            ),
            many => bail!(
                "{} invites are pending; name one:\n{}",
                many.len(),
                list(&many.iter().collect::<Vec<_>>())
            ),
        };
    };
    match pick_by_id(&pending, |p| p.invite_id.as_str(), q) {
        Ok(Some(p)) => return Ok(found(p)),
        Err(hits) => bail!("{q:?} matches several invites:\n{}", list(&hits)),
        Ok(None) => {}
    }
    let by_name: Vec<&PendingInvite> = pending
        .iter()
        .filter(|p| paired_name(p).is_some_and(|n| n.trim().eq_ignore_ascii_case(q.trim())))
        .collect();
    match by_name.as_slice() {
        [one] => Ok(found(one)),
        [] => bail!("no pending invite matches {q:?}; see `dashbeam inbox`"),
        many => bail!("{q:?} matches several invites:\n{}", list(many)),
    }
}

/// `90` -> "2 min", `3599` -> "1 h" (rounded to the minute).
fn format_duration(secs: u64) -> String {
    if secs < 60 {
        return format!("{secs} s");
    }
    let mins = (secs + 30) / 60;
    match (mins / 60, mins % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

// ---------------------------------------------------------------- up / stop / status

/// Logs to stderr: the node's info lines in the background log (and with
/// `quiet` false); in a terminal running `up`, only our own warnings, since
/// networking libraries warn about every failed handshake. `RUST_LOG` wins.
fn init_tracing(background: bool, quiet: bool) {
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

async fn up(dir: &Path, args: UpArgs, iroh_secret_was_set: bool) -> Result<i32> {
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

async fn stop(dir: &Path) -> Result<i32> {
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

async fn status(dir: &Path, json: bool) -> Result<i32> {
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

// ---------------------------------------------------------------- pairing

/// How long `pair <nearby device>` waits for the other side to accept.
const NEARBY_PAIR_WAIT: Duration = Duration::from_secs(120);

enum PairMode {
    Host,
    Join(String),
    Nearby(String),
}

/// A pairing code (JSON, or a bare endpoint id) joins; anything else names a
/// nearby device. A bare id that a nearby device has is that device.
async fn pair_mode(c: &mut Client, args: PairArgs) -> Result<PairMode> {
    if let Some(code) = args.join {
        return Ok(PairMode::Join(code));
    }
    let Some(target) = args.target.filter(|_| !args.host) else {
        return Ok(PairMode::Host);
    };
    let t = target.trim();
    if engine::PairingTicket::decode(t).is_err() {
        return Ok(PairMode::Nearby(target));
    }
    if !t.starts_with('{') {
        let nearby: Vec<Value> = c.call(Request::ListNearby).await?;
        if lists_endpoint(&nearby, t) {
            return Ok(PairMode::Nearby(target));
        }
    }
    Ok(PairMode::Join(target))
}

/// Whether `ListNearby`'s JSON (camelCase, as `NearbyDevice` serializes) has `id`.
fn lists_endpoint(nearby: &[Value], id: &str) -> bool {
    nearby.iter().any(|d| {
        d["endpointId"]
            .as_str()
            .is_some_and(|e| e.eq_ignore_ascii_case(id))
    })
}

async fn pair(dir: &Path, args: PairArgs, json: bool) -> Result<i32> {
    let mut c = node(dir).await?;
    let before: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
    let ttl = args.ttl.unwrap_or(DEFAULT_PAIR_HOST_TTL);
    match pair_mode(&mut c, args).await? {
        PairMode::Host => {
            let code: String = c
                .call(Request::HostPairing {
                    ttl_secs: Some(ttl),
                })
                .await?;
            if json {
                println!("{}", serde_json::to_string(&code)?);
            } else {
                eprintln!(
                    "pairing open for {}; on the other device run `dashbeam pair <code>` or enter the code in the app:",
                    format_duration(ttl)
                );
                println!("{code}");
                eprintln!("waiting for a device to pair (Ctrl-C closes pairing)…");
            }
            let deadline = tokio::time::Instant::now() + Duration::from_secs(ttl);
            match wait_paired(&mut c, &before, deadline, json, None).await? {
                Waited::Paired | Waited::Declined => Ok(0),
                Waited::Interrupted => {
                    // This connection may be mid-request; close on a fresh one.
                    let _: Value = node(dir).await?.call(Request::StopHostPairing).await?;
                    eprintln!("pairing closed");
                    Ok(EXIT_INTERRUPTED)
                }
                Waited::TimedOut => {
                    eprintln!("dashbeam: pairing code expired with no device paired");
                    Ok(1)
                }
            }
        }
        PairMode::Join(code) => {
            let _: Value = c.call(Request::Join { code }).await?;
            let now: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
            let new = newly_paired(&before, &now);
            emit(json, &new, || {
                if new.is_empty() {
                    println!("paired");
                }
                print_paired(&new);
            })
        }
        PairMode::Nearby(device) => pair_nearby(&mut c, &before, &device, json).await,
    }
}

/// `pair <nearby device>`: accepts its waiting pair request (after showing
/// its verification code on a terminal), or sends ours and waits.
async fn pair_nearby(
    c: &mut Client,
    before: &[PairedDeviceInfo],
    device: &str,
    json: bool,
) -> Result<i32> {
    let target: PairTarget = c
        .call(Request::FindPairTarget {
            device: device.to_string(),
        })
        .await?;
    let name = safe(&target.name);
    let code = short_fingerprint(&target.endpoint_id);
    // An unpaired device picks its own name, so accepting its request takes
    // a person comparing the code, or a query that is the code (or id) itself.
    let by_identity = agent::devices::names_identity(device, &target.endpoint_id);
    if target.waiting && (json || !std::io::stdin().is_terminal()) && !by_identity {
        bail!(
            "{name} ({code}) asked to pair; to accept it without a terminal, name it by its verification code: dashbeam pair {code}"
        );
    }
    if target.waiting && !json && std::io::stdin().is_terminal() {
        let q = format!(
            "\"{name}\" asked to pair, verification code {code}. Check that {name} shows the same code. Pair?"
        );
        if !crate::prompt::ask_yes_no(q).await {
            let _: Value = c
                .call(Request::DeclinePairRequest {
                    device: target.endpoint_id.clone(),
                })
                .await?;
            eprintln!("declined {name} ({code})");
            return Ok(1);
        }
    }
    let r: PairNearbyResult = c
        .call(Request::PairNearby {
            device: target.endpoint_id.clone(),
        })
        .await?;
    if json {
        println!("{}", serde_json::to_string(&r)?);
    }
    match r.outcome {
        PairOutcome::Accepted => {
            if !json {
                println!("paired with {name} ({code})");
            }
            return Ok(0);
        }
        PairOutcome::NotDelivered => {
            eprintln!("dashbeam: the pair request could not be delivered to {name}");
            return Ok(1);
        }
        PairOutcome::Requested => {}
    }
    if !json {
        let me: DeviceInfo = c.call(Request::Identity).await?;
        let my_code = short_fingerprint(&me.endpoint_id);
        eprintln!("pair request sent to {name}");
        eprintln!(
            "on {name}, accept it in the app or run: dashbeam pair {}",
            crate::prompt::cli_arg(&me.display_name, &my_code)
        );
        eprintln!(
            "{name} will show \"{}\" with verification code {my_code}",
            safe(&me.display_name)
        );
        eprintln!("waiting for {name} to accept (Ctrl-C stops waiting)…");
    }
    let deadline = tokio::time::Instant::now() + NEARBY_PAIR_WAIT;
    match wait_paired(c, before, deadline, json, Some(&target.endpoint_id)).await? {
        Waited::Paired => Ok(0),
        Waited::Declined => {
            eprintln!("dashbeam: {name} declined the pair request");
            Ok(1)
        }
        Waited::Interrupted => Ok(EXIT_INTERRUPTED),
        Waited::TimedOut => {
            eprintln!(
                "dashbeam: no answer within {}; {name} can still accept for a few minutes, so check `dashbeam devices` later",
                format_duration(NEARBY_PAIR_WAIT.as_secs())
            );
            Ok(1)
        }
    }
}

enum Waited {
    Paired,
    Declined,
    Interrupted,
    TimedOut,
}

/// Polls until a device not in `before` is paired (and prints it), the pair
/// request we sent to `asked` is declined, Ctrl-C, or `deadline`.
async fn wait_paired(
    c: &mut Client,
    before: &[PairedDeviceInfo],
    deadline: tokio::time::Instant,
    json: bool,
    asked: Option<&str>,
) -> Result<Waited> {
    let mut ctrl_c = Interrupts::listen();
    while tokio::time::Instant::now() < deadline {
        let poll = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let devices = c
                .call::<Vec<PairedDeviceInfo>>(Request::ListDevices)
                .await?;
            let declined = match asked {
                Some(id) => c
                    .call::<PairRequests>(Request::ListPairRequests)
                    .await?
                    .sent
                    .iter()
                    .any(|r| r.declined && r.endpoint_id.eq_ignore_ascii_case(id)),
                None => false,
            };
            anyhow::Ok((devices, declined))
        };
        let (now, declined) = tokio::select! {
            now = poll => now?,
            () = ctrl_c.next() => return Ok(Waited::Interrupted),
        };
        let new = newly_paired(before, &now);
        if !new.is_empty() {
            if !json {
                print_paired(&new);
            }
            return Ok(Waited::Paired);
        }
        if declined {
            return Ok(Waited::Declined);
        }
    }
    Ok(Waited::TimedOut)
}

fn print_paired(devices: &[&PairedDeviceInfo]) {
    for d in devices {
        println!(
            "paired with {} ({})",
            safe(&d.display_name),
            short_fingerprint(&d.endpoint_id)
        );
    }
}

fn newly_paired<'a>(
    before: &[PairedDeviceInfo],
    now: &'a [PairedDeviceInfo],
) -> Vec<&'a PairedDeviceInfo> {
    now.iter()
        .filter(|d| d.pairing_status.is_active())
        .filter(|d| {
            !before
                .iter()
                .any(|b| b.endpoint_id == d.endpoint_id && b.pairing_status.is_active())
        })
        .collect()
}

async fn trust(dir: &Path, device: String, trusted: bool, json: bool) -> Result<i32> {
    let d: PairedDeviceInfo = node(dir)
        .await?
        .call(Request::Trust { device, trusted })
        .await?;
    emit(json, &d, || {
        let what = if d.trusted { "trusted" } else { "untrusted" };
        println!(
            "{} ({}) is now {what}",
            safe(&d.display_name),
            short_fingerprint(&d.endpoint_id)
        );
    })
}

async fn inbox(dir: &Path, action: Option<InboxAction>, json: bool) -> Result<i32> {
    let mut c = node(dir).await?;
    match action {
        None => {
            let pending: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
            let pairs = c.call::<PairRequests>(Request::ListPairRequests).await?;
            emit(json, &pending, || {
                if pending.is_empty() && pairs.incoming.is_empty() {
                    println!("no pending invites");
                }
                for r in &pairs.incoming {
                    let code = short_fingerprint(&r.endpoint_id);
                    println!(
                        "pair      {} ({code}) wants to pair; accept with: dashbeam pair {}",
                        safe(&r.sender_name),
                        crate::prompt::cli_arg(&r.sender_name, &code)
                    );
                }
                for p in &pending {
                    let what = match &p.text_preview {
                        Some(_) => "message".to_string(),
                        None => format!("{} file(s), {}", p.file_count, format_bytes(p.total_size)),
                    };
                    println!(
                        "{}  {} ({})  {what}",
                        short_id(&p.invite_id),
                        safe(&p.sender_name),
                        short_fingerprint(&p.endpoint_id),
                    );
                    match &p.text_preview {
                        Some(text) => println!("    {}", display_safe_multiline(text)),
                        None if !p.file_names.is_empty() => {
                            println!("    {}", safe(&p.file_names.join(", ")))
                        }
                        None => {}
                    }
                }
            })
        }
        Some(InboxAction::Accept {
            invite,
            out,
            no_wait,
        }) => {
            let save_to = save_dir(out)?;
            let (invite_id, from) = match resolve_invite(&mut c, invite.as_deref()).await {
                Ok(found) => found,
                Err(e) => match pair_request_hint(&mut c, invite.as_deref()).await? {
                    Some(hint) => bail!("{e:#}\n{hint}"),
                    None => return Err(e),
                },
            };
            if !json {
                eprintln!(
                    "accepting from {from} into {}",
                    safe(&save_to.display().to_string())
                );
            }
            let rec: TransferRecord = c
                .call(Request::AcceptIncoming {
                    invite_id,
                    dir: Some(save_to),
                })
                .await?;
            finish_transfer(dir, &mut c, rec, no_wait, json, TransferStatus::Received).await
        }
        Some(InboxAction::Decline { invite }) => {
            let (invite_id, from) = match resolve_invite(&mut c, invite.as_deref()).await {
                Ok(found) => found,
                // Not an invite: maybe a pair request.
                Err(e) => {
                    let pairs = c.call::<PairRequests>(Request::ListPairRequests).await?;
                    let query = match (invite.as_deref(), pairs.incoming.as_slice()) {
                        (Some(q), _) => q.to_string(),
                        (None, [one]) => one.endpoint_id.clone(),
                        _ => return Err(e),
                    };
                    let Ok(r) = c
                        .call::<PairRequest>(Request::DeclinePairRequest { device: query })
                        .await
                    else {
                        return Err(e);
                    };
                    return emit(json, &r, || {
                        println!(
                            "declined the pair request from {} ({})",
                            safe(&r.sender_name),
                            short_fingerprint(&r.endpoint_id)
                        )
                    });
                }
            };
            let _: Value = c.call(Request::DeclineIncoming { invite_id }).await?;
            emit(json, &Value::Null, || println!("declined {from}"))
        }
    }
}

/// For `inbox accept` that found no invite: a waiting pair request it could
/// have meant, and how to accept it.
async fn pair_request_hint(c: &mut Client, query: Option<&str>) -> Result<Option<String>> {
    let pairs = c.call::<PairRequests>(Request::ListPairRequests).await?;
    let matches = |r: &&PairRequest| {
        query.is_none_or(|q| {
            r.sender_name.trim().eq_ignore_ascii_case(q.trim())
                || short_fingerprint(&r.endpoint_id).eq_ignore_ascii_case(q.trim())
        })
    };
    Ok(pairs.incoming.iter().find(matches).map(|r| {
        let code = short_fingerprint(&r.endpoint_id);
        format!(
            "{} ({code}) asked to pair; accept with: dashbeam pair {}",
            safe(&r.sender_name),
            crate::prompt::cli_arg(&r.sender_name, &code)
        )
    }))
}

/// `dashbeam receive` with no ticket: waits for the next send from a paired
/// device, asks (unless `yes`), and downloads it into the current folder (or
/// `out`). A trusted device's send, which needs no answer, is followed into
/// the receive folder instead.
async fn receive_next(
    dir: &Path,
    out: Option<PathBuf>,
    yes: bool,
    no_wait: bool,
    json: bool,
) -> Result<i32> {
    let ask = !yes;
    if ask && (json || !std::io::stdin().is_terminal()) {
        bail!("not on a terminal, so nobody can answer; pass --yes to accept the next send");
    }
    let save_to = save_dir(out)?;
    let mut c = node(dir).await?;
    let code = wait_for_send(dir, &mut c, &save_to, ask, no_wait, json).await;
    drop(c);
    // Best effort: unrenewed, the claim lapses within seconds anyway.
    if let Ok(mut c) = node(dir).await {
        let _: Result<Value> = c.call(Request::ReleaseReceive { dir: save_to }).await;
    }
    code
}

/// The body of [`receive_next`], holding the claim on `save_to` while it waits.
async fn wait_for_send(
    dir: &Path,
    c: &mut Client,
    save_to: &Path,
    ask: bool,
    no_wait: bool,
    json: bool,
) -> Result<i32> {
    let inbound = |after_seq| Request::ListTransfers {
        after_seq,
        direction: Some(Direction::Inbound),
    };
    // Only transfers that start from now on; invites already waiting count.
    // A record's seq moves on every update, so earlier ones are known by id.
    let earlier: Vec<TransferRecord> = c.call(inbound(None)).await?;
    let base = earlier.iter().map(|r| r.seq).max();
    let earlier: std::collections::HashSet<String> = earlier.into_iter().map(|r| r.id).collect();
    let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
    if !json {
        eprintln!(
            "waiting for a paired device to send (Ctrl-C stops); saving into {}",
            safe(&save_to.display().to_string())
        );
        if devices.iter().any(|d| d.trusted) {
            eprintln!("a trusted device's send is saved here too, without asking");
        }
    }
    let mut noted = std::collections::HashSet::new();
    let mut ctrl_c = Interrupts::listen();
    loop {
        let _: Value = c
            .call(Request::ClaimReceive {
                dir: save_to.to_path_buf(),
            })
            .await?;
        let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
        let paired = |id: &str| {
            devices
                .iter()
                .find(|d| d.pairing_status.is_active() && d.endpoint_id.eq_ignore_ascii_case(id))
        };
        let mut pending: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
        pending.sort_by_key(|p| p.received_at_ms);
        for p in pending.iter().filter(|p| p.text_preview.is_none()) {
            let Some(d) = paired(&p.endpoint_id) else {
                if noted.insert(p.invite_id.clone()) && !json {
                    eprintln!(
                        "{} ({}), not paired, wants to send {} file(s); see `dashbeam inbox`",
                        safe(&p.sender_name),
                        short_fingerprint(&p.endpoint_id),
                        p.file_count
                    );
                }
                continue;
            };
            let from = format!(
                "{} ({})",
                safe(&d.display_name),
                short_fingerprint(&p.endpoint_id)
            );
            let names = invite_names(c, p).await?;
            let what = match names.as_slice() {
                [] if p.file_count == 1 => "1 file".to_string(),
                [] => format!("{} files", p.file_count),
                [one] => safe(one),
                names => format!("{} items: {}", names.len(), safe(&names.join(", "))),
            };
            let what = format!("{what} ({})", format_bytes(p.total_size));
            if ask && !crate::prompt::ask_yes_no(format!("Accept {what} from {from}?")).await {
                let _: Value = c
                    .call(Request::DeclineIncoming {
                        invite_id: p.invite_id.clone(),
                    })
                    .await?;
                eprintln!("declined {from}");
                return Ok(1);
            }
            let rec: TransferRecord = c
                .call(Request::AcceptIncoming {
                    invite_id: p.invite_id.clone(),
                    dir: Some(save_to.to_path_buf()),
                })
                .await?;
            return finish_transfer(dir, c, rec, no_wait, json, TransferStatus::Received).await;
        }
        // A trusted device's send started without asking.
        let started: Vec<TransferRecord> = c.call(inbound(base)).await?;
        if let Some(rec) = started
            .into_iter()
            .find(|r| !r.message && !earlier.contains(&r.id))
        {
            if !json {
                eprintln!("receiving from {}", safe(&peer_name(&rec)));
            }
            return finish_transfer(dir, c, rec, no_wait, json, TransferStatus::Received).await;
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(1)) => {}
            () = ctrl_c.next() => {
                eprintln!("stopped waiting");
                return Ok(EXIT_INTERRUPTED);
            }
        }
    }
}

/// An invite's file names, which arrive a moment after the invite: waits up
/// to 2 s for them, else returns none.
async fn invite_names(c: &mut Client, p: &PendingInvite) -> Result<Vec<String>> {
    let mut names = p.file_names.clone();
    for _ in 0..8 {
        if !names.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        let now: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
        match now.into_iter().find(|n| n.invite_id == p.invite_id) {
            Some(n) => names = n.file_names,
            None => break,
        }
    }
    Ok(names)
}

async fn msg(dir: &Path, action: MsgAction, json: bool) -> Result<i32> {
    let mut c = node(dir).await?;
    match action {
        MsgAction::Send {
            device,
            text,
            no_wait,
            ..
        } => {
            let m: Message = c
                .call(Request::SendMessage {
                    device,
                    text: text.join(" "),
                })
                .await?;
            let Some(id) = m.transfer_id.clone().filter(|_| !no_wait) else {
                return emit(json, &m, || {
                    println!(
                        "queued for {} (transfer {})",
                        safe(&peer_label(&m)),
                        m.transfer_id.as_deref().unwrap_or("-")
                    )
                });
            };
            let rec: TransferRecord = c.call(Request::GetTransfer { id }).await?;
            finish_transfer(dir, &mut c, rec, false, json, TransferStatus::Delivered).await
        }
        MsgAction::Wait { timeout } => {
            let list: Vec<Message> = c
                .call(Request::WaitMessages {
                    timeout_secs: timeout.min(ipc::MAX_WAIT_SECS),
                })
                .await?;
            emit(json, &list, || print_messages(&list))?;
            // 2 = nothing arrived, so scripts can loop on it.
            Ok(if list.is_empty() { 2 } else { 0 })
        }
        MsgAction::List => {
            let list: Vec<Message> = c.call(Request::ListMessages { after_seq: None }).await?;
            emit(json, &list, || print_messages(&list))
        }
    }
}

fn peer_label(m: &Message) -> String {
    m.peer
        .name
        .clone()
        .or_else(|| m.sender_name.clone())
        .or_else(|| m.peer.endpoint_id.clone())
        .unwrap_or_else(|| "-".into())
}

// ---------------------------------------------------------------- printing

fn print_messages(list: &[Message]) {
    if list.is_empty() {
        println!("no messages");
    }
    for m in list {
        let arrow = match m.direction {
            Direction::Outbound => "->",
            Direction::Inbound => "<-",
        };
        println!(
            "[{}] {arrow} {}:\n{}\n",
            m.seq,
            safe(&peer_label(m)),
            display_safe_multiline(&m.text)
        );
    }
}

/// Rows padded into columns two spaces apart (the last column unpadded).
fn print_table(rows: &[Vec<String>]) {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |i: usize| {
        rows.iter()
            .filter_map(|r| r.get(i))
            .map(|c| c.chars().count())
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..cols).map(width).collect();
    for row in rows {
        let mut line = String::new();
        for (i, cell) in row.iter().enumerate() {
            if i + 1 == row.len() {
                line.push_str(cell);
            } else {
                let pad = widths[i] - cell.chars().count();
                line.push_str(&format!("{cell}{}  ", " ".repeat(pad)));
            }
        }
        println!("{}", line.trim_end());
    }
}

fn print_devices(devices: &[PairedDeviceInfo]) {
    if devices.is_empty() {
        println!("no paired devices");
    }
    let rows: Vec<Vec<String>> = devices
        .iter()
        .map(|d| {
            let mut state = vec![
                if d.online { "online" } else { "offline" }.to_string(),
                if d.trusted { "trusted" } else { "untrusted" }.to_string(),
            ];
            if !d.pairing_status.is_active() {
                state.push(format!("({:?})", d.pairing_status));
            }
            vec![
                safe(&d.display_name),
                device_type_label(&d.device_type),
                short_fingerprint(&d.endpoint_id),
                state.join(", "),
            ]
        })
        .collect();
    print_table(&rows);
}

fn print_nearby(nearby: &[Value], waiting: &PairRequests, paired: &[&PairedDeviceInfo]) {
    let asked = |id: &str| {
        waiting
            .incoming
            .iter()
            .any(|r| r.endpoint_id.eq_ignore_ascii_case(id))
    };
    // (name, code) of each unpaired device, for the hint below the table.
    let mut new: Vec<(String, String)> = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    for d in nearby {
        let id = d["endpointId"].as_str().unwrap_or("");
        let name = d["displayName"].as_str().unwrap_or("(unidentified)");
        let code = safe(d["fingerprint"].as_str().unwrap_or("?"));
        new.push((name.to_string(), code.clone()));
        rows.push(vec![
            safe(name),
            device_type_label(d["deviceType"].as_str().unwrap_or("?")),
            code,
            if asked(id) { "asked to pair" } else { "" }.to_string(),
        ]);
    }
    // Asked from out of sight (another subnet, or gone quiet since).
    for r in &waiting.incoming {
        if !nearby
            .iter()
            .any(|d| d["endpointId"].as_str() == Some(r.endpoint_id.as_str()))
        {
            let code = short_fingerprint(&r.endpoint_id);
            new.push((r.sender_name.clone(), code.clone()));
            rows.push(vec![
                safe(&r.sender_name),
                device_type_label(&r.device_type),
                code,
                "asked to pair".to_string(),
            ]);
        }
    }
    for d in paired {
        rows.push(vec![
            safe(&d.display_name),
            device_type_label(&d.device_type),
            short_fingerprint(&d.endpoint_id),
            "paired".to_string(),
        ]);
    }
    print_table(&rows);
    // What to do next, on stderr so the table alone can be piped.
    match new.as_slice() {
        [] if paired.is_empty() => println!("no nearby devices"),
        [] => eprintln!("no new devices nearby"),
        [(name, code)] => {
            let verb = if waiting.incoming.is_empty() {
                "pair"
            } else {
                "accept"
            };
            eprintln!(
                "to {verb}: dashbeam pair {}",
                crate::prompt::cli_arg(name, code)
            );
        }
        _ if !waiting.incoming.is_empty() => {
            eprintln!("to pair or accept: dashbeam pair <name or code>")
        }
        _ => eprintln!("to pair: dashbeam pair <name or code>"),
    }
}

/// A device type as people read it: `[laptop]`, and `[cli]` for a
/// `dashbeam` node (`agent` on the wire, which the apps already know).
fn device_type_label(t: &str) -> String {
    let t = match t {
        t if agent::service::is_cli_device_type(t) => "cli",
        "" => "?",
        other => other,
    };
    format!("[{}]", safe(t))
}

fn print_transfers(list: &[TransferRecord]) {
    if list.is_empty() {
        println!("no transfers");
    }
    for r in list {
        let dir = match r.direction {
            Direction::Outbound => "out",
            Direction::Inbound => "in ",
        };
        let peer = r
            .peer
            .as_ref()
            .and_then(|p| p.name.clone().or(p.endpoint_id.clone()))
            .map(|p| safe(&p))
            .unwrap_or_else(|| "-".into());
        println!(
            "{}  {dir}  {:<20}  {:<16}  {}  ({})",
            short_id(&r.id),
            status_str(r.status),
            peer,
            safe(&r.file_names.join(", ")),
            format_bytes(r.total_bytes)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_endpoint_id_finds_its_nearby_device() {
        let id = "71621c683203fe9788c8d96aaee7f74bee849cfc84cc52e5e58682dc7065d160";
        let nearby = vec![serde_json::to_value(engine::NearbyDevice {
            endpoint_id: id.to_string(),
            fingerprint: String::new(),
            display_name: Some("Dev B".into()),
            device_type: Some("CLI".into()),
            os: None,
            identified: true,
        })
        .unwrap()];
        assert!(lists_endpoint(&nearby, id));
        assert!(lists_endpoint(&nearby, &id.to_uppercase()));
        assert!(!lists_endpoint(&nearby, &id[..60]));
    }

    fn parse(args: &[&str]) -> Result<Cmd, clap::Error> {
        Cli::try_parse_from([&["dashbeam"], args].concat()).map(|c| c.command)
    }

    #[test]
    fn send_waits_unless_told_not_to() {
        let no_wait = |args: &[&str]| match parse(args).unwrap() {
            Cmd::Send { no_wait, .. } | Cmd::Receive { no_wait, .. } => no_wait,
            Cmd::Msg {
                action: MsgAction::Send { no_wait, .. },
            } => no_wait,
            other => panic!("unexpected {other:?}"),
        };
        assert!(!no_wait(&["send", "Phone", "a.txt"]));
        assert!(no_wait(&["send", "Phone", "a.txt", "--no-wait"]));
        // The old flag still parses and changes nothing.
        assert!(!no_wait(&["send", "Phone", "a.txt", "--wait"]));
        assert!(!no_wait(&["receive", "ticket"]));
        assert!(no_wait(&["receive", "ticket", "--no-wait"]));
        assert!(!no_wait(&["msg", "send", "Phone", "hi", "there"]));
        assert!(no_wait(&["msg", "send", "Phone", "hi", "--no-wait"]));
        assert!(parse(&["send", "Phone", "a.txt", "--wait", "--no-wait"]).is_err());
    }

    #[test]
    fn share_and_inbox_accept_wait_unless_told_not_to() {
        match parse(&["share", "a.txt"]).unwrap() {
            Cmd::Share { no_wait, .. } => assert!(!no_wait),
            other => panic!("unexpected {other:?}"),
        }
        match parse(&["share", "a.txt", "--no-wait"]).unwrap() {
            Cmd::Share { no_wait, .. } => assert!(no_wait),
            other => panic!("unexpected {other:?}"),
        }
        match parse(&["inbox", "accept"]).unwrap() {
            Cmd::Inbox {
                action:
                    Some(InboxAction::Accept {
                        invite,
                        out,
                        no_wait,
                    }),
            } => assert!(invite.is_none() && out.is_none() && !no_wait),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn receive_without_a_ticket_waits_for_a_send() {
        let args = |a: &[&str]| match parse(a).unwrap() {
            Cmd::Receive { ticket, yes, .. } => (ticket, yes),
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(args(&["receive"]), (None, false));
        assert_eq!(args(&["receive", "-y"]), (None, true));
        assert_eq!(args(&["receive", "t"]), (Some("t".into()), false));
        // `--yes` answers the question a ticket never asks.
        assert!(parse(&["receive", "t", "--yes"]).is_err());
    }

    #[test]
    fn pair_takes_a_code_a_device_or_nothing() {
        let args = |a: &[&str]| match parse(a).unwrap() {
            Cmd::Pair(p) => (p.target, p.host, p.join, p.ttl),
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(args(&["pair"]), (None, false, None, None));
        assert_eq!(
            args(&["pair", "--ttl", "60"]),
            (None, false, None, Some(60))
        );
        assert_eq!(args(&["pair", "Laptop"]).0.as_deref(), Some("Laptop"));
        // The old flags still work.
        assert!(args(&["pair", "--host"]).1);
        assert_eq!(args(&["pair", "--join", "c"]).2.as_deref(), Some("c"));
        // A ttl only means something when showing a code.
        assert!(parse(&["pair", "Laptop", "--ttl", "60"]).is_err());
        assert!(parse(&["pair", "--host", "Laptop"]).is_err());
    }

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

    #[test]
    fn receive_takes_a_ticket_or_a_link() {
        let t = "blobabc123";
        assert_eq!(ticket_from_arg(t), t);
        assert_eq!(ticket_from_arg(&receive_link(t)), t);
        let pasted = format!(
            "Private transfer - Sent with DashBeam\n\n{}",
            receive_link(t)
        );
        assert_eq!(ticket_from_arg(&pasted), t);
        assert_eq!(
            ticket_from_arg("https://app.dashbeam.net/receive?ticket=a%2Fb+c"),
            "a/b c"
        );
        // Another page's ticket parameter is not a receive link.
        let other = "https://app.dashbeam.net/settings?ticket=x";
        assert_eq!(ticket_from_arg(other), other);
    }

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

    #[test]
    fn device_types_read_as_people_say_them() {
        assert_eq!(device_type_label("agent"), "[cli]");
        assert_eq!(device_type_label("CLI"), "[cli]");
        assert_eq!(device_type_label("laptop"), "[laptop]");
        assert_eq!(device_type_label(""), "[?]");
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(format_duration(45), "45 s");
        assert_eq!(format_duration(90), "2 min");
        assert_eq!(format_duration(3599), "1 h");
        assert_eq!(format_duration(3600), "1 h");
        assert_eq!(format_duration(5400), "1 h 30 min");
    }
}
