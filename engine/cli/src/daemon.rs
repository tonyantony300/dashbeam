//! Auto-starting the node: connect if one is running, else spawn a detached
//! `dashbeam up --background` and wait for its socket.

use crate::ipc::{self, Build, Client, Request, StartedBy, StatusInfo};
use agent::lock::NodeLock;
use anyhow::{bail, Context, Result};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const POLL: Duration = Duration::from_millis(250);
const START_TIMEOUT: Duration = Duration::from_secs(30);
/// `up` exit code when the data dir's node lock is already held.
pub const EXIT_ALREADY_RUNNING: i32 = 2;

/// Returns a client for the node serving `data_dir`, starting one in the
/// background if none is running. A stale socket (node killed) is removed
/// only when the node lock proves no node owns it.
pub async fn ensure_node(data_dir: &Path) -> Result<Client> {
    match Client::connect(data_dir).await {
        Ok(c) => return refresh_if_outdated(data_dir, c).await,
        Err(e) if ipc::is_not_running(&e) => {}
        Err(e) => return Err(e),
    }
    start_node(data_dir).await
}

/// A node from an older build (dashbeam was upgraded or reinstalled since it
/// started): restarted when it started in the background and nothing waits
/// on it, else kept, with a warning.
async fn refresh_if_outdated(data_dir: &Path, mut c: Client) -> Result<Client> {
    let Some(why) = c.hello().build.outdated_for(Build::current()) else {
        return Ok(c);
    };
    if c.hello().started_by == StartedBy::Auto {
        let st: StatusInfo = c.call(Request::Status).await?;
        if st.active_transfers == 0 && st.pending_invites == 0 && st.pending_pair_requests == 0 {
            drop(c);
            eprintln!("dashbeam: {why}; restarting it");
            stop_node(data_dir).await?;
            return start_node(data_dir).await;
        }
    }
    eprintln!("dashbeam: warning: {why}; run `dashbeam stop` once it is idle to restart it");
    Ok(c)
}

/// Starts a background node for `data_dir` and connects to it.
async fn start_node(data_dir: &Path) -> Result<Client> {
    let mut child = spawn_if_unlocked(data_dir)?;
    let log = agent::paths::log_path(data_dir);
    let deadline = tokio::time::Instant::now() + START_TIMEOUT;
    loop {
        tokio::time::sleep(POLL).await;
        if let Some(c) = &child {
            if let Some(status) = c.exited()? {
                // Exit 2 means another starter won the race; keep polling for it.
                if status.code() != Some(EXIT_ALREADY_RUNNING) {
                    bail!(
                        "the dashbeam node failed to start ({status}); see {}{}",
                        log.display(),
                        log_tail(&log)
                    );
                }
                child = None;
            }
        }
        match Client::connect(data_dir).await {
            Ok(client) => return Ok(client),
            Err(e) if ipc::is_not_running(&e) => {
                // The lock holder may be a node shutting down (socket already
                // gone, lock still held for a few seconds): spawn once it lets go.
                if child.is_none() {
                    child = spawn_if_unlocked(data_dir)?;
                }
            }
            Err(e) => return Err(e),
        }
        if tokio::time::Instant::now() >= deadline {
            bail!(
                "timed out after {}s waiting for the dashbeam node to start; see {}",
                START_TIMEOUT.as_secs(),
                log.display()
            );
        }
    }
}

/// Stops the node serving `dir` and waits for its process to exit; `false`
/// when none was running.
pub async fn stop_node(dir: &Path) -> Result<bool> {
    let Some(stopping) = ipc::request_stop(dir).await? else {
        return Ok(false);
    };
    // Wait for the process to exit so a following `up` or auto-start can't race it.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    loop {
        let gone = match stopping.pid {
            Some(pid) => !process_alive(pid),
            None => NodeLock::acquire(dir).is_ok(),
        };
        if gone {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            bail!("the dashbeam node did not exit within 30s");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    Ok(true)
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // Signal 0 only checks existence; EPERM still means it exists.
    // SAFETY: kill(2) with signal 0 sends nothing.
    let rc = unsafe { libc::kill(pid, 0) };
    rc == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return false;
        }
        let mut code = 0;
        let ok = GetExitCodeProcess(handle, &mut code);
        let _ = CloseHandle(handle);
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

/// A spawned node, reaped on its own thread from the start, so it never
/// lingers as a zombie of a long-lived caller (mcp), even when this wait is
/// cancelled or gives up.
struct Spawned(mpsc::Receiver<std::io::Result<ExitStatus>>);

impl Spawned {
    fn new(mut child: Child) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(child.wait());
        });
        Self(rx)
    }

    /// The exit status once the node has exited.
    fn exited(&self) -> Result<Option<ExitStatus>> {
        match self.0.try_recv() {
            Ok(status) => Ok(Some(status.context("wait for the dashbeam node")?)),
            Err(_) => Ok(None),
        }
    }
}

/// Spawns a background node if no node holds the lock, first removing the
/// stale socket. `None` while the lock is held (a node starting or stopping).
fn spawn_if_unlocked(data_dir: &Path) -> Result<Option<Spawned>> {
    let lock = match NodeLock::acquire(data_dir) {
        Ok(lock) => lock,
        Err(e) if e.to_string().contains("already running") => return Ok(None),
        Err(e) => return Err(e),
    };
    let sock = agent::paths::socket_path(data_dir);
    match std::fs::remove_file(&sock) {
        Ok(()) => tracing::debug!("removed stale socket {}", sock.display()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e).with_context(|| format!("remove {}", sock.display())),
    }
    drop(lock);
    spawn_background(data_dir).map(|c| Some(Spawned::new(c)))
}

fn spawn_background(data_dir: &Path) -> Result<Child> {
    let exe = std::env::current_exe().context("locate the dashbeam binary")?;
    let log_path = agent::paths::log_path(data_dir);
    let log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .with_context(|| format!("open {}", log_path.display()))?;
    let mut cmd = Command::new(exe);
    cmd.arg("up")
        .arg("--background")
        .arg("--data-dir")
        .arg(data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log);
    // Never pin the caller's directory; the daemon gets absolute paths only.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.current_dir("/");
        // Own process group: the caller's Ctrl-C or terminal hangup doesn't reach it.
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // The client was spawned with an inheritable stdout pipe (`Command::output`).
        // Windows gives that handle to every child, so the daemon would keep the
        // pipe open and the caller's `output()` would wait forever. Drop the
        // inherit flag before spawning; Rust marks the daemon's own stdio itself.
        clear_stdio_inherit();
        use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, CREATE_NO_WINDOW};
        // Own hidden console: no window pops up under a GUI MCP host, closing the
        // caller's terminal doesn't kill the node, and its Ctrl-C doesn't reach it.
        cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        cmd.current_dir(data_dir);
    }
    cmd.spawn().context("spawn dashbeam up --background")
}

#[cfg(windows)]
fn clear_stdio_inherit() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    unsafe {
        for handle in [
            std::io::stdin().as_raw_handle(),
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ] {
            if !handle.is_null() {
                let _ = SetHandleInformation(handle as _, HANDLE_FLAG_INHERIT, 0);
            }
        }
    }
}

/// Last few log lines, for a start failure message.
fn log_tail(path: &Path) -> String {
    let Ok(text) = std::fs::read_to_string(path) else {
        return String::new();
    };
    let lines: Vec<&str> = text.lines().rev().take(5).collect();
    if lines.is_empty() {
        return String::new();
    }
    let mut out = String::from(":");
    for l in lines.into_iter().rev() {
        out.push_str("\n  ");
        out.push_str(l);
    }
    out
}
