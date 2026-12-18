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

mod follow;
mod inbox;
mod lifecycle;
mod msg;
mod output;
mod pair;
mod share;

pub(crate) use follow::absolutize;
use follow::{finish_transfer, resolve_transfer, save_dir};
use inbox::{inbox, receive_next};
use lifecycle::{init_tracing, status, stop, up};
use msg::msg;
use output::{print_devices, print_nearby, print_transfers, status_str};
use pair::{pair, scan_if_just_started, trust};
use share::print_share;
pub(crate) use share::{receive_link, ticket_from_arg};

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
            // Fresh names, in case a device was renamed. Best effort: a node
            // from an older build doesn't know the request.
            let _ = c.call::<Value>(Request::RefreshNearby).await;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
