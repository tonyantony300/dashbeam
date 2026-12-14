//! Relay URL parsing and the default relay set.
//!
//! Kept free of any platform-specific dependency so the shared config path
//! (`build_discovery_mode`) can validate a Nostr discovery config on every
//! target, including the web build that never opens a relay connection.

use anyhow::anyhow;
use url::Url;

/// Relays prefilled in a fresh configuration. All three advertise NIP-01/09/11
/// and NIP-40 expiration; `relay.ditto.pub` also speaks NIP-42, so it doubles
/// as the reference for a private, authenticated relay.
///
/// This list is mirrored by the frontend; keep the two in step. Rust owns it
/// because the device node starts before the webview and needs relays when no
/// settings have been saved yet.
pub const DEFAULT_RELAYS: [&str; 3] = [
    "wss://nos.lol",
    "wss://relay.ditto.pub",
    "wss://relay.primal.net",
];

/// How many relays a lookup may be configured with.
pub const MAX_RELAYS: usize = 8;

/// The default relay list as owned strings.
pub fn default_relays() -> Vec<String> {
    DEFAULT_RELAYS.iter().map(|url| url.to_string()).collect()
}

/// Parses and checks relay URLs before they reach a lookup.
///
/// `wss://` only, except loopback `ws://` so local and test relays work without
/// certificates. Credentials, a missing host, and an oversized list are
/// rejected rather than ignored.
pub fn parse_relays(relays: &[String]) -> anyhow::Result<Vec<Url>> {
    if relays.len() > MAX_RELAYS {
        return Err(anyhow!("at most {MAX_RELAYS} discovery relays are allowed"));
    }
    relays
        .iter()
        .enumerate()
        .map(|(index, raw)| {
            // Errors name the position, never the value: a rejected URL can carry
            // credentials, and native startup logs these strings.
            let position = index + 1;
            let url = Url::parse(raw.trim())
                .map_err(|_| anyhow!("relay {position} is not a valid URL"))?;
            if url.host_str().is_none() {
                return Err(anyhow!("relay {position} has no host"));
            }
            if !url.username().is_empty() || url.password().is_some() {
                return Err(anyhow!("relay {position} must not embed credentials"));
            }
            match url.scheme() {
                "wss" => Ok(url),
                "ws" if is_loopback_host(&url) => Ok(url),
                _ => Err(anyhow!(
                    "relay {position} must use wss (plain ws only for loopback)"
                )),
            }
        })
        .collect()
}

/// True for a loopback host: `localhost`, or any address in a loopback range.
///
/// Uses `Url::host()` so IPv6 brackets are handled by the parser, and
/// `IpAddr::is_loopback` so `127.0.0.0/8` and `::1` match the way the rest of
/// the engine treats them. One implementation for parsing, record validation and
/// dialing: three separate copies drifted apart once already.
pub fn is_loopback_host(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(addr)) => addr.is_loopback(),
        Some(url::Host::Ipv6(addr)) => addr.is_loopback(),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        let parsed = parse_relays(&default_relays()).expect("defaults must parse");
        assert_eq!(parsed.len(), DEFAULT_RELAYS.len());
        assert!(parsed.iter().all(|url| url.scheme() == "wss"));
    }

    #[test]
    fn accepts_wss_and_loopback_ws() {
        assert!(parse_relays(&["wss://relay.example.com".into()]).is_ok());
        assert!(parse_relays(&["ws://127.0.0.1:7777".into()]).is_ok());
        assert!(parse_relays(&["ws://localhost:7777".into()]).is_ok());
        assert!(parse_relays(&["ws://[::1]:7777".into()]).is_ok());
        // 127.0.0.0/8, like `IpAddr::is_loopback` in the engine.
        assert!(parse_relays(&["ws://127.0.0.2:7777".into()]).is_ok());
    }

    #[test]
    fn rejects_bad_schemes_hosts_and_credentials() {
        assert!(parse_relays(&["ws://relay.example.com".into()]).is_err());
        assert!(parse_relays(&["https://relay.example.com".into()]).is_err());
        assert!(parse_relays(&["not a url".into()]).is_err());
        assert!(parse_relays(&["wss://user:pass@relay.example.com".into()]).is_err());
        // The error must not echo the URL: it can carry credentials, and startup logs it.
        let err = parse_relays(&["wss://user:pass@relay.example.com".into()])
            .expect_err("credentials are rejected");
        let text = err.to_string();
        assert!(!text.contains("user"), "{text}");
        assert!(!text.contains("pass"), "{text}");
        assert!(text.contains("relay 1"), "{text}");
        assert!(parse_relays(&["wss://".into()]).is_err());
    }

    #[test]
    fn rejects_too_many_relays() {
        let too_many = vec!["wss://r.example".to_string(); MAX_RELAYS + 1];
        assert!(parse_relays(&too_many).is_err());
        let just_enough = vec!["wss://r.example".to_string(); MAX_RELAYS];
        assert!(parse_relays(&just_enough).is_ok());
    }

    #[test]
    fn whitespace_is_trimmed() {
        let parsed = parse_relays(&["  wss://relay.example.com  ".into()]).unwrap();
        assert_eq!(parsed[0].as_str(), "wss://relay.example.com/");
    }
}
