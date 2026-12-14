use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Who on the local network sees this node's name. `everyone` (the default,
/// as in the app) lets nearby devices find it and send pair requests, which
/// still need a yes at an `up` terminal or `pairing.authorized`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoverabilitySetting {
    #[default]
    Everyone,
    PairedOnly,
    Off,
}

impl DiscoverabilitySetting {
    pub fn to_engine(self) -> engine::Discoverability {
        match self {
            Self::Everyone => engine::Discoverability::Everyone,
            Self::PairedOnly => engine::Discoverability::PairedOnly,
            Self::Off => engine::Discoverability::Off,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorizedPeer {
    pub endpoint_id: String,
    #[serde(default)]
    pub relay_url: Option<String>,
    #[serde(default)]
    pub trust: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PairingConfig {
    pub authorized: Vec<AuthorizedPeer>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    pub name: Option<String>,
    pub receive_dir: Option<PathBuf>,
    pub discoverability: DiscoverabilitySetting,
    pub relay: Option<engine::RelayConfigArg>,
    pub discovery: Option<engine::DiscoveryConfigArg>,
    pub invite_timeout_secs: u64,
    /// How long a send to an offline device waits for it to come back; 0 fails at once.
    pub offline_hold_secs: u64,
    pub ticket_ttl_secs: u64,
    pub max_ticket_receive_bytes: Option<u64>,
    /// Folders MCP clients may send and share from (absolute). Empty means
    /// no limit. The CLI is never limited.
    pub mcp_allowed_paths: Vec<PathBuf>,
    pub pairing: PairingConfig,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            name: None,
            receive_dir: None,
            discoverability: DiscoverabilitySetting::default(),
            relay: None,
            discovery: None,
            invite_timeout_secs: 600,
            offline_hold_secs: 3600,
            ticket_ttl_secs: 3600,
            max_ticket_receive_bytes: None,
            mcp_allowed_paths: Vec::new(),
            pairing: PairingConfig::default(),
        }
    }
}

/// Longest accepted duration (30 days), so deadline arithmetic never overflows.
pub const MAX_DURATION_SECS: u64 = 30 * 24 * 60 * 60;

/// Rejects a duration setting outside `min..=MAX_DURATION_SECS`.
pub fn check_secs(field: &str, secs: u64, min: u64) -> Result<()> {
    if secs < min || secs > MAX_DURATION_SECS {
        bail!("{field} must be between {min} and {MAX_DURATION_SECS} seconds, got {secs}");
    }
    Ok(())
}

impl AgentConfig {
    /// Load `<data_dir>/config.toml`; a missing file yields defaults.
    pub fn load(data_dir: &Path) -> Result<Self> {
        let path = data_dir.join("config.toml");
        let mut config: Self = match std::fs::read_to_string(&path) {
            Ok(s) => toml::from_str(&s).with_context(|| format!("parse {}", path.display()))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e).with_context(|| format!("read {}", path.display())),
        };
        config
            .validate()
            .with_context(|| format!("invalid {}", path.display()))?;
        config.canonicalize_peer_ids();
        Ok(config)
    }

    /// Rewrites valid authorized ids (hex or base32) to the hex form that
    /// trust, pairing and tickets compare against. Invalid ids are kept so
    /// startup rejects them with the offending value.
    pub fn canonicalize_peer_ids(&mut self) {
        for peer in &mut self.pairing.authorized {
            if let Some(id) = engine::canonical_endpoint_id(&peer.endpoint_id) {
                peer.endpoint_id = id;
            }
        }
    }

    pub fn validate(&self) -> Result<()> {
        check_secs("invite_timeout_secs", self.invite_timeout_secs, 1)?;
        check_secs("offline_hold_secs", self.offline_hold_secs, 0)?;
        check_secs("ticket_ttl_secs", self.ticket_ttl_secs, 1)?;
        if let Some(p) = self.mcp_allowed_paths.iter().find(|p| !p.is_absolute()) {
            bail!("mcp_allowed_paths entries must be absolute, got {}", p.display());
        }
        Ok(())
    }

    /// A relative `receive_dir` is relative to the data dir, never the
    /// process cwd (which is `/` for an auto-started node).
    pub fn receive_dir(&self, data_dir: &Path) -> PathBuf {
        match &self.receive_dir {
            Some(dir) => data_dir.join(dir),
            None => data_dir.join("received"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_when_missing() {
        let d = tempfile::tempdir().unwrap();
        let c = AgentConfig::load(d.path()).unwrap();
        assert_eq!(c.invite_timeout_secs, 600);
        assert_eq!(c.offline_hold_secs, 3600);
        assert_eq!(c.ticket_ttl_secs, 3600);
        assert_eq!(c.discoverability, DiscoverabilitySetting::Everyone);
        assert_eq!(c.max_ticket_receive_bytes, None);
        assert_eq!(c.receive_dir(d.path()), d.path().join("received"));
    }

    #[test]
    fn config_rejects_out_of_range_durations() {
        let d = tempfile::tempdir().unwrap();
        for bad in [
            "invite_timeout_secs = 18446744073709551615",
            "invite_timeout_secs = 0",
            "offline_hold_secs = 9999999999",
            "ticket_ttl_secs = 0",
        ] {
            std::fs::write(d.path().join("config.toml"), bad).unwrap();
            let err = format!("{:#}", AgentConfig::load(d.path()).unwrap_err());
            let field = bad.split(' ').next().unwrap();
            assert!(err.contains(field), "{bad}: {err}");
        }
        std::fs::write(d.path().join("config.toml"), "offline_hold_secs = 0").unwrap();
        assert_eq!(AgentConfig::load(d.path()).unwrap().offline_hold_secs, 0);
    }

    #[test]
    fn config_rejects_dangerous_key() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("config.toml"),
            "dangerously_allow_agent_pairing = true\n",
        )
        .unwrap();
        assert!(AgentConfig::load(d.path()).is_err());
    }

    #[test]
    fn config_parses_authorized_peers() {
        let d = tempfile::tempdir().unwrap();
        // An absolute receive_dir on every OS (a TOML literal keeps `\` intact).
        let rx = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("config.toml"),
            format!(
                r#"
name = "Box"
discoverability = "off"
receive_dir = '{}'

[[pairing.authorized]]
endpoint_id = "aaa"
trust = true

[[pairing.authorized]]
endpoint_id = "bbb"
relay_url = "https://relay.example"
"#,
                rx.path().display()
            ),
        )
        .unwrap();
        let c = AgentConfig::load(d.path()).unwrap();
        assert_eq!(c.pairing.authorized.len(), 2);
        assert!(c.pairing.authorized[0].trust);
        assert!(!c.pairing.authorized[1].trust);
        assert_eq!(c.discoverability, DiscoverabilitySetting::Off);
        assert_eq!(c.receive_dir(d.path()), rx.path());
    }

    #[test]
    fn authorized_ids_are_stored_as_hex() {
        let hex = "cd409d03701cc2f99532ef05bcb8aa015ce324c3b764145e4d458b3ecc5ce89a";
        let base32 = "zvaj2a3qdtbptfjs54c3zofkafoogjgdw5sbixsniwft5tc45cna";
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("config.toml"),
            format!(
                "[[pairing.authorized]]\nendpoint_id = \"{base32}\"\n\n\
                 [[pairing.authorized]]\nendpoint_id = \"{hex}\"\n\n\
                 [[pairing.authorized]]\nendpoint_id = \"not-an-id\"\n"
            ),
        )
        .unwrap();
        let c = AgentConfig::load(d.path()).unwrap();
        let ids: Vec<_> = c.pairing.authorized.iter().map(|p| p.endpoint_id.as_str()).collect();
        // Invalid ids are left for startup to reject with its own message.
        assert_eq!(ids, [hex, hex, "not-an-id"]);
    }

    #[test]
    fn mcp_allowed_paths_must_be_absolute() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("config.toml"), "mcp_allowed_paths = [\"rel/dir\"]").unwrap();
        let err = format!("{:#}", AgentConfig::load(d.path()).unwrap_err());
        assert!(err.contains("mcp_allowed_paths"), "{err}");

        let abs = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("config.toml"),
            format!("mcp_allowed_paths = ['{}']", abs.path().display()),
        )
        .unwrap();
        let c = AgentConfig::load(d.path()).unwrap();
        assert_eq!(c.mcp_allowed_paths, vec![abs.path().to_path_buf()]);
        assert!(AgentConfig::default().mcp_allowed_paths.is_empty());
    }

    #[test]
    fn relative_receive_dir_is_under_data_dir() {
        let c = AgentConfig {
            receive_dir: Some(PathBuf::from("inbox/files")),
            ..AgentConfig::default()
        };
        let data = Path::new("/data/agent");
        assert_eq!(c.receive_dir(data), data.join("inbox/files"));
    }
}
