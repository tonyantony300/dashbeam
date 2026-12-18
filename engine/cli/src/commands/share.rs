//! Share links: the web app's receive link, and reading a ticket back out of one.

use super::output::format_duration;
use super::*;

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
pub(super) fn print_share(rec: &TransferRecord, ticket: &str, qr: bool) {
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
