//! Interactive approver for `dashbeam up` in a terminal.

use agent::approver::{async_trait, Approver};
use std::io::{BufRead, Write};
use std::time::Duration;
use tokio::sync::{mpsc, Mutex};

/// Bidi controls that can visually reorder the rest of a line.
fn is_bidi_control(c: char) -> bool {
    matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
}

/// Makes a peer-supplied string (display name, file name…) safe to print on a
/// terminal: drops control characters (ESC, C1, newlines) and bidi overrides,
/// so a name can't rewrite or hide the rest of the line (e.g. the fingerprint).
pub fn display_safe(s: &str) -> String {
    s.chars()
        .filter(|&c| !c.is_control() && !is_bidi_control(c))
        .collect()
}

/// Like [`display_safe`] but keeps newlines and tabs, for multi-line messages
/// (errors listing candidate devices).
pub fn display_safe_multiline(s: &str) -> String {
    s.chars()
        .filter(|&c| c == '\n' || c == '\t' || (!c.is_control() && !is_bidi_control(c)))
        .collect()
}

/// The verification code of an endpoint id (`BEFW-7AY2-KH4C`), the same one
/// the apps and `dashbeam nearby` show; the first 8 chars of anything else.
pub fn short_fingerprint(endpoint_id: &str) -> String {
    engine::short_fingerprint(endpoint_id)
        .unwrap_or_else(|| display_safe(endpoint_id).chars().take(8).collect())
}

/// `y`/`yes` (any case) is yes; anything else, including empty, is no.
pub fn parse_answer(line: &str) -> bool {
    matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes")
}

/// Asks a `[y/N]` question on stderr; only `y`/`yes` is yes.
pub async fn ask_yes_no(question: String) -> bool {
    tokio::task::spawn_blocking(move || {
        eprint!("{question} [y/N] ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        match std::io::stdin().lock().read_line(&mut line) {
            Ok(0) | Err(_) => false,
            Ok(_) => parse_answer(&line),
        }
    })
    .await
    .unwrap_or(false)
}

/// `name` as a command-line argument to show in a hint: bare when it is
/// plain, quoted when it has spaces, else `fallback` (the verification code)
/// when quoting it would differ between shells.
pub fn cli_arg(name: &str, fallback: &str) -> String {
    let name = display_safe(name);
    let plain = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '.');
    if !name.is_empty() && name.chars().all(plain) {
        name
    } else if !name.trim().is_empty()
        && name.chars().all(|c| plain(c) || c == ' ')
        && name.trim() == name
    {
        format!("\"{name}\"")
    } else {
        fallback.to_string()
    }
}

/// `text` as a QR code drawn with half blocks, two rows per line, with the
/// quiet zone; `None` if it doesn't fit in one.
pub fn qr_text(text: &str) -> Option<String> {
    use qrcode::render::unicode::Dense1x2;
    let code = qrcode::QrCode::with_error_correction_level(text, qrcode::EcLevel::L).ok()?;
    // Drawn for a dark terminal: dark modules stay blank, light ones (and
    // the quiet zone around the code) are filled.
    Some(
        code.render::<Dense1x2>()
            .dark_color(Dense1x2::Light)
            .light_color(Dense1x2::Dark)
            .build(),
    )
}

pub fn format_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut unit = 0;
    while v >= 1000.0 && unit < UNITS.len() - 1 {
        v /= 1000.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

/// The one `\r` line `up` keeps redrawing at the bottom (a transfer's
/// progress). Anything else printed goes through [`say`], which clears it
/// first; nothing draws it while a question waits for an answer.
mod status_line {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    static WIDTH: Mutex<usize> = Mutex::new(0);
    static ASKING: AtomicBool = AtomicBool::new(false);

    pub fn draw(text: &str) {
        if ASKING.load(Ordering::SeqCst) {
            return;
        }
        let mut width = WIDTH.lock().unwrap_or_else(|e| e.into_inner());
        let pad = width.saturating_sub(text.chars().count());
        eprint!("\r{text}{}", " ".repeat(pad));
        let _ = std::io::stderr().flush();
        *width = text.chars().count();
    }

    pub fn clear() {
        let mut width = WIDTH.lock().unwrap_or_else(|e| e.into_inner());
        if *width > 0 {
            eprint!("\r{}\r", " ".repeat(*width));
            *width = 0;
        }
    }

    pub fn asking(on: bool) {
        if on {
            clear();
        }
        ASKING.store(on, Ordering::SeqCst);
    }
}

pub use status_line::{clear as clear_status, draw as draw_status};

/// Prints a line on stderr below whatever status line is showing.
pub fn say(line: &str) {
    status_line::clear();
    eprintln!("{line}");
}

/// Asks on stderr and reads `y/N` from stdin. One question at a time; no
/// answer within `timeout` (or stdin closed) counts as "no".
pub struct TtyApprover {
    timeout: Duration,
    lines: Mutex<mpsc::UnboundedReceiver<String>>,
    /// Where accepted files go: `<receive_dir>/<sender folder>/`.
    receive_dir: Option<std::path::PathBuf>,
}

impl TtyApprover {
    /// Says where accepted files are saved: `<receive_dir>/<sender>/`.
    pub fn saving_into(mut self, receive_dir: std::path::PathBuf) -> Self {
        self.receive_dir = Some(receive_dir);
        self
    }

    /// Reads stdin on a dedicated thread for the life of the process.
    pub fn new(timeout: Duration) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        std::thread::Builder::new()
            .name("dashbeam-stdin".into())
            .spawn(move || {
                for line in std::io::stdin().lock().lines() {
                    let Ok(line) = line else { break };
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            })
            .expect("spawn stdin reader");
        Self::with_lines(rx, timeout)
    }

    /// Answers come from `lines` instead of stdin (for tests).
    pub fn with_lines(lines: mpsc::UnboundedReceiver<String>, timeout: Duration) -> Self {
        Self {
            timeout,
            lines: Mutex::new(lines),
            receive_dir: None,
        }
    }

    async fn ask(&self, question: &str) -> bool {
        let mut lines = self.lines.lock().await;
        // Drop anything typed while no question was showing.
        while lines.try_recv().is_ok() {}
        status_line::asking(true);
        let _done = Asked;
        eprint!("\n{question} [y/N] ");
        let _ = std::io::stderr().flush();
        // The caller may drop this future (the request expired, or was
        // answered over the API); say so, so a late `y` isn't read as an
        // answer to this question once the next one shows.
        let open = OpenQuestion;
        let answer = match tokio::time::timeout(self.timeout, lines.recv()).await {
            Ok(Some(answer)) => parse_answer(&answer),
            Ok(None) => false,
            Err(_) => {
                eprintln!("\nno answer, declined");
                false
            }
        };
        std::mem::forget(open);
        answer
    }
}

/// Lets the status line draw again once a question is over.
struct Asked;

impl Drop for Asked {
    fn drop(&mut self) {
        status_line::asking(false);
    }
}

/// Lives while a question is on screen without an answer.
struct OpenQuestion;

impl Drop for OpenQuestion {
    fn drop(&mut self) {
        eprintln!("\n(request expired or was answered elsewhere; that question is closed)");
    }
}

#[async_trait]
impl Approver for TtyApprover {
    async fn approve_pairing(&self, name: &str, endpoint_id: &str) -> bool {
        let name = display_safe(name);
        let q = format!(
            "\"{name}\" wants to pair, verification code {}. Check that {name} shows the same code. Pair?",
            short_fingerprint(endpoint_id)
        );
        self.ask(&q).await
    }

    async fn approve_invite(
        &self,
        name: &str,
        endpoint_id: &str,
        file_count: u32,
        total_size: u64,
    ) -> bool {
        let files = if file_count == 1 { "file" } else { "files" };
        let into = self
            .receive_dir
            .as_ref()
            .map(|d| d.join(agent::inbound::sender_folder(name, endpoint_id)))
            .map(|d| format!(" into {}", display_safe(&d.display().to_string())))
            .unwrap_or_default();
        let q = format!(
            "Accept {file_count} {files} ({}) from \"{}\" ({}){into}?",
            format_bytes(total_size),
            display_safe(name),
            short_fingerprint(endpoint_id)
        );
        self.ask(&q).await
    }

    // A person is at the terminal, so paired-untrusted invites are asked here.
    fn answers_paired_invites(&self) -> bool {
        true
    }

    fn paired(&self, name: &str, endpoint_id: &str) {
        say(&paired_message(name, endpoint_id));
    }
}

/// Shown once a pair request answered here is saved: `up` keeps running, so
/// say how to leave.
fn paired_message(name: &str, endpoint_id: &str) -> String {
    format!(
        "Paired with \"{}\" ({}). Press Ctrl-C to stop this node, or leave it running to receive.",
        display_safe(name),
        short_fingerprint(endpoint_id)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_fingerprint() {
        assert!(parse_answer("y"));
        assert!(parse_answer(" YES \n"));
        assert!(!parse_answer(""));
        assert!(!parse_answer("n"));
        assert!(!parse_answer("yep"));
        assert_eq!(short_fingerprint("0123456789abcdef"), "01234567");
        assert_eq!(
            short_fingerprint("090b6f831a51f8297d32bba1249f80c2d0c92f3664a0ad70adf2a50839f72564"),
            "BEFW-7AY2-KH4C"
        );
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1_500_000), "1.5 MB");
    }

    #[test]
    fn cli_args_stay_safe_to_paste() {
        assert_eq!(cli_arg("windows", "CODE"), "windows");
        assert_eq!(cli_arg("Office PC", "CODE"), "\"Office PC\"");
        assert_eq!(cli_arg("Tony's Mac", "CODE"), "CODE");
        assert_eq!(cli_arg("a$b", "CODE"), "CODE");
        assert_eq!(cli_arg(" pad", "CODE"), "CODE");
        assert_eq!(cli_arg("", "CODE"), "CODE");
    }

    #[test]
    fn paired_message_names_the_device_and_how_to_stop() {
        assert_eq!(
            paired_message("windows\x1b[2K", "090b6f831a51f829"),
            "Paired with \"windows[2K\" (090b6f83). Press Ctrl-C to stop this node, \
             or leave it running to receive."
        );
    }

    #[test]
    fn display_safe_strips_terminal_and_bidi_controls() {
        // ESC sequences: clear line, move cursor, recolor; plus a C1 CSI.
        let evil = "Mallory\x1b[2K\r\x1b[1A\x1b[32mTrusted Mac\u{9b}31m\x07";
        let safe = display_safe(evil);
        assert!(!safe.chars().any(|c| c.is_control()), "{safe:?}");
        assert_eq!(safe, "Mallory[2K[1A[32mTrusted Mac31m");
        // RLO/PDI etc. would visually reorder the fingerprint after the name.
        let bidi = "Bob\u{202E}fdcba\u{202C}\u{2066}x\u{2069}\u{200F}";
        assert_eq!(display_safe(bidi), "Bobfdcbax");
        assert_eq!(display_safe("Tony's Mac Agent"), "Tony's Mac Agent");
        assert_eq!(
            display_safe_multiline("a\x1b[2J\n  b\u{202E}c"),
            "a[2J\n  bc"
        );
    }

    #[tokio::test]
    async fn yes_no_timeout_and_stale_input() {
        let (tx, rx) = mpsc::unbounded_channel();
        let a = TtyApprover::with_lines(rx, Duration::from_millis(200));
        assert!(a.answers_paired_invites());

        // Typed before the question: ignored, then times out to "no".
        tx.send("y".into()).unwrap();
        assert!(!a.approve_pairing("Box", "abcdef0123").await);

        let tx2 = tx.clone();
        let answer = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            tx2.send("y".into()).unwrap();
        });
        assert!(a.approve_invite("Box", "abcdef0123", 2, 10).await);
        answer.await.unwrap();

        drop(tx);
        assert!(
            !a.approve_pairing("Box", "abcdef0123").await,
            "closed stdin is no"
        );
    }
}
