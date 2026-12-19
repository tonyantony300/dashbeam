use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

use anyhow::Context;
use data_encoding::HEXLOWER;
use iroh::SecretKey;
use protocol::{
    default_device_type, detect_os, is_placeholder_display_name, normalize_display_name,
    DeviceMetaFile, PairedDevice, PairedDeviceList, PairingStatus,
};
use serde::{Deserialize, Serialize};

use crate::identity_store;

#[derive(Debug)]
pub struct DeviceIdentity {
    pub secret_key: SecretKey,
    meta: RwLock<DeviceMetaFile>,
    meta_path: PathBuf,
    /// Broadcasts the current [`DeviceInfo`] whenever it changes (e.g. local rename).
    info_tx: tokio::sync::watch::Sender<DeviceInfo>,
    /// Set when keychain identity differed from device.json on load.
    pub identity_rotated: bool,
    pub previous_endpoint_id: Option<String>,
}

impl DeviceIdentity {
    pub fn endpoint_id(&self) -> String {
        HEXLOWER.encode(self.secret_key.public().as_bytes())
    }

    pub fn display_name(&self) -> String {
        self.meta
            .read()
            .expect("device meta lock")
            .display_name
            .clone()
    }

    pub fn device_type(&self) -> String {
        self.meta
            .read()
            .expect("device meta lock")
            .device_type
            .clone()
    }

    pub fn os(&self) -> String {
        self.meta.read().expect("device meta lock").os.clone()
    }

    pub fn watch_info(&self) -> tokio::sync::watch::Receiver<DeviceInfo> {
        self.info_tx.subscribe()
    }

    pub fn set_display_name(&self, name: &str) -> anyhow::Result<DeviceInfo> {
        let normalized = normalize_display_name(name).map_err(anyhow::Error::msg)?;
        let mut meta = self.meta.write().expect("device meta lock");
        meta.display_name = normalized;
        meta.name_is_custom = true;
        meta.migrate();
        Self::write_meta(&self.meta_path, &meta)?;
        let info = DeviceInfo {
            endpoint_id: self.endpoint_id(),
            display_name: meta.display_name.clone(),
            device_type: meta.device_type.clone(),
            os: meta.os.clone(),
        };
        self.info_tx.send_replace(info.clone());
        Ok(info)
    }
}

pub struct PairedDeviceStore {
    path: PathBuf,
    /// Serializes all read-modify-write cycles so concurrent callers don't
    /// race on the shared `.tmp` rename path.
    file_lock: Mutex<()>,
}

impl PairedDeviceStore {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            path: data_dir.join("paired-devices.json"),
            file_lock: Mutex::new(()),
        }
    }

    /// The guard protects no in-memory state, so poisoning would only turn a
    /// one-off panic into a permanently unusable store.
    fn lock_file(&self) -> std::sync::MutexGuard<'_, ()> {
        self.file_lock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn list(&self) -> anyhow::Result<Vec<PairedDevice>> {
        let file = self.read_file()?;
        Ok(file.devices)
    }

    pub fn get(&self, endpoint_id: &str) -> anyhow::Result<Option<PairedDevice>> {
        let id = endpoint_id.to_lowercase();
        Ok(self
            .list()?
            .into_iter()
            .find(|d| d.endpoint_id.to_lowercase() == id))
    }

    pub fn remember(&self, device: PairedDevice) -> anyhow::Result<PairedDevice> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = device.endpoint_id.to_lowercase();
        if let Some(existing) = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
        {
            existing.display_name = device.display_name;
            existing.device_type = device.device_type;
            existing.os = device.os;
            existing.last_seen_at = device.last_seen_at;
            if device.relay_url.is_some() {
                existing.relay_url = device.relay_url;
            }
            existing.pairing_status = PairingStatus::Active;
            existing.name_is_custom = device.name_is_custom;
            let saved = existing.clone();
            self.write_file(&file)?;

            return Ok(saved);
        }
        file.devices.push(device.clone());
        self.write_file(&file)?;

        Ok(device)
    }

    pub fn rename(&self, endpoint_id: &str, display_name: &str) -> anyhow::Result<PairedDevice> {
        let normalized = normalize_display_name(display_name).map_err(anyhow::Error::msg)?;
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        let existing = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
            .context("paired device not found")?;
        existing.display_name = normalized;
        existing.name_is_custom = true;
        let saved = existing.clone();
        self.write_file(&file)?;
        Ok(saved)
    }

    /// Updates a paired device's self-reported identity (display name, device
    /// type, OS) received over a paired control link. Respects a local custom
    /// nickname set via [`Self::rename`] so the peer cannot overwrite it.
    /// Returns `Some` only when at least one field changed.
    pub fn update_remote_identity(
        &self,
        endpoint_id: &str,
        display_name: &str,
        device_type: &str,
        os: &str,
    ) -> anyhow::Result<Option<PairedDevice>> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        let Some(existing) = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
        else {
            return Ok(None);
        };
        if !existing.pairing_status.is_active() {
            return Ok(None);
        }
        let mut changed = false;
        if !existing.name_is_custom {
            if let Ok(name) = normalize_display_name(display_name) {
                if name != existing.display_name {
                    existing.display_name = name;
                    changed = true;
                }
            }
        }
        let device_type = device_type.trim();
        if !device_type.is_empty()
            && device_type.chars().count() <= DeviceMetaFile::MAX_DISPLAY_NAME_CHARS
            && device_type != existing.device_type
        {
            existing.device_type = device_type.to_string();
            changed = true;
        }
        let os = os.trim();
        if !os.is_empty()
            && os.chars().count() <= DeviceMetaFile::MAX_DISPLAY_NAME_CHARS
            && os != existing.os
        {
            existing.os = os.to_string();
            changed = true;
        }
        if !changed {
            return Ok(None);
        }
        let saved = existing.clone();
        self.write_file(&file)?;
        Ok(Some(saved))
    }

    /// Fills in identity fields still holding pair-time fallbacks (the
    /// id-prefix name, an unknown OS) from the peer's own `Identity` reply.
    /// Never overwrites a real or user-chosen name. `Some` when it changed.
    pub fn heal_identity(
        &self,
        endpoint_id: &str,
        display_name: &str,
        device_type: &str,
        os: &str,
    ) -> anyhow::Result<Option<PairedDevice>> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        let Some(existing) = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
        else {
            return Ok(None);
        };
        if !existing.pairing_status.is_active() {
            return Ok(None);
        }
        let mut changed = false;
        if has_fallback_name(existing) {
            if let Ok(name) = normalize_display_name(display_name) {
                if name != existing.display_name {
                    existing.display_name = name;
                    changed = true;
                }
            }
        }
        if existing.os.is_empty() && !os.trim().is_empty() {
            existing.os = os.trim().to_string();
            if !device_type.trim().is_empty() {
                existing.device_type = device_type.trim().to_string();
            }
            changed = true;
        }
        if !changed {
            return Ok(None);
        }
        let saved = existing.clone();
        self.write_file(&file)?;
        Ok(Some(saved))
    }

    pub fn trust_paired_device(
        &self,
        endpoint_id: &str,
        trust: bool,
    ) -> anyhow::Result<PairedDevice> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        let existing = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
            .context("paired device not found")?;
        existing.trusted = trust;
        let saved = existing.clone();
        self.write_file(&file)?;
        Ok(saved)
    }

    pub fn forget(&self, endpoint_id: &str) -> anyhow::Result<()> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        file.devices
            .retain(|d| d.endpoint_id.to_lowercase() != id);
        self.write_file(&file)?;
        Ok(())
    }

    pub fn touch(&self, endpoint_id: &str, last_seen_at: u64) -> anyhow::Result<()> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        if let Some(existing) = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
        {
            existing.last_seen_at = last_seen_at;
            self.write_file(&file)?;
        }
        Ok(())
    }

    /// Replaces a known device's relay hint. Returns true when it changed.
    pub fn set_relay_url(&self, endpoint_id: &str, relay_url: &str) -> anyhow::Result<bool> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        let Some(existing) = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
        else {
            return Ok(false);
        };
        if existing.relay_url.as_deref() == Some(relay_url) {
            return Ok(false);
        }
        existing.relay_url = Some(relay_url.to_string());
        self.write_file(&file)?;
        Ok(true)
    }

    pub fn mark_unpaired_remotely(&self, endpoint_id: &str) -> anyhow::Result<Option<PairedDevice>> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let id = endpoint_id.to_lowercase();
        let saved = if let Some(existing) = file
            .devices
            .iter_mut()
            .find(|d| d.endpoint_id.to_lowercase() == id)
        {
            existing.pairing_status = PairingStatus::UnpairedRemotely;
            Some(existing.clone())
        } else {
            None
        };
        if saved.is_some() {
            self.write_file(&file)?;
        }
        Ok(saved)
    }

    pub fn mark_stale_after_local_identity_rotation(&self) -> anyhow::Result<usize> {
        let _guard = self.lock_file();
        let mut file = self.read_file()?;
        let mut updated = 0usize;
        for device in &mut file.devices {
            if device.pairing_status == PairingStatus::Active {
                device.pairing_status = PairingStatus::StaleLocalIdentity;
                updated += 1;
            }
        }
        if updated > 0 {
            self.write_file(&file)?;

        }
        Ok(updated)
    }

    fn read_file(&self) -> anyhow::Result<PairedDeviceList> {
        if !self.path.exists() {
            return Ok(PairedDeviceList::default());
        }
        let raw = std::fs::read_to_string(&self.path)
            .with_context(|| format!("read {}", self.path.display()))?;
        Ok(serde_json::from_str(&raw).unwrap_or_default())
    }

    fn write_file(&self, list: &PairedDeviceList) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(list)?)?;
        std::fs::rename(&tmp, &self.path)?;
        Ok(())
    }
}

impl DeviceIdentity {
    fn write_meta(path: &Path, meta: &DeviceMetaFile) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(meta)?)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }
}

/// This device's auto-detected name. iOS hides the user-assigned name, so it
/// is built from the model and the endpoint id instead.
fn detected_display_name(endpoint_id: &str) -> String {
    #[cfg(target_os = "ios")]
    {
        protocol::ios_default_display_name(&ios_machine_id(), endpoint_id)
    }
    #[cfg(not(target_os = "ios"))]
    {
        let _ = endpoint_id;
        protocol::default_display_name()
    }
}

/// `hw.machine`, e.g. `iPhone16,1`. The simulator reports its host CPU there
/// and the simulated model in an env var.
#[cfg(target_os = "ios")]
fn ios_machine_id() -> String {
    use std::ffi::{c_char, c_int, c_void, CStr};

    if let Ok(model) = std::env::var("SIMULATOR_MODEL_IDENTIFIER") {
        return model;
    }
    extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *mut c_void,
            newlen: usize,
        ) -> c_int;
    }
    let name = c"hw.machine";
    let mut len = 0usize;
    // SAFETY: a null buffer asks only for the length; `len` is a valid out pointer.
    let ok = unsafe {
        sysctlbyname(
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    } == 0;
    if !ok || len == 0 {
        return String::new();
    }
    let mut buf = vec![0u8; len];
    // SAFETY: `buf` is writable for `len` bytes, and sysctl writes at most that.
    let ok = unsafe {
        sysctlbyname(
            name.as_ptr(),
            buf.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    } == 0;
    if !ok {
        return String::new();
    }
    buf.truncate(len);
    let machine = CStr::from_bytes_until_nul(&buf)
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    tracing::debug!(machine = %machine, "iOS hardware model");
    machine
}

/// Identity loading knobs. Default matches the desktop app's behavior.
#[derive(Debug, Clone)]
pub struct IdentityOptions {
    pub honor_env_secret: bool,
    /// Pinned device type; `None` auto-detects.
    pub device_type: Option<String>,
    /// Display name for new/placeholder metadata; `None` uses the host name.
    pub default_display_name: Option<String>,
}

impl Default for IdentityOptions {
    fn default() -> Self {
        Self {
            honor_env_secret: true,
            device_type: None,
            default_display_name: None,
        }
    }
}

/// The record still carries pair-time fallbacks that [`PairedDeviceStore::heal_identity`] can fill.
pub fn needs_identity_heal(device: &PairedDevice) -> bool {
    has_fallback_name(device) || device.os.is_empty()
}

/// The name a failed pair-time identity probe leaves: the id's first 8 chars
/// (when not explicitly chosen by the user).
fn has_fallback_name(device: &PairedDevice) -> bool {
    if device.name_is_custom {
        return false;
    }
    let prefix: String = device.endpoint_id.chars().take(8).collect();
    device.display_name.eq_ignore_ascii_case(&prefix)
}

pub fn load_or_create_identity(data_dir: &Path) -> anyhow::Result<DeviceIdentity> {
    load_or_create_identity_with(data_dir, &IdentityOptions::default())
}

pub fn load_or_create_identity_with(
    data_dir: &Path,
    opts: &IdentityOptions,
) -> anyhow::Result<DeviceIdentity> {
    std::fs::create_dir_all(data_dir)?;
    let meta_path = data_dir.join("device.json");
    let fresh_name = |endpoint_id: &str| {
        opts.default_display_name
            .clone()
            .unwrap_or_else(|| detected_display_name(endpoint_id))
    };

    let outcome = identity_store::load_or_create_secret_with(data_dir, opts.honor_env_secret)?;
    let secret = outcome.secret;
    // Node identity is only for the persistent control endpoint. Share/receive
    // sessions use ephemeral keys via get_or_create_secret() so they do not
    // collide with this endpoint on the relay.
    let endpoint_id = HEXLOWER.encode(secret.public().as_bytes());

    let mut identity_rotated = false;
    let mut previous_endpoint_id = None;
    let mut meta = if meta_path.exists() {
        let raw = std::fs::read_to_string(&meta_path)?;
        let mut meta: DeviceMetaFile =
            serde_json::from_str(&raw).context("invalid device.json")?;
        if meta.endpoint_id.to_lowercase() != endpoint_id {
            identity_rotated = true;
            previous_endpoint_id = Some(meta.endpoint_id.clone());
            tracing::warn!("device.json endpoint_id mismatch; syncing to persisted identity");


            meta.endpoint_id = endpoint_id;
        }
        meta.migrate();
        // Refresh the auto-detected name only when the user has not renamed.
        // iOS names are derived (model + code), so they are always kept current.
        if !meta.name_is_custom
            && (cfg!(target_os = "ios") || is_placeholder_display_name(&meta.display_name))
        {
            meta.display_name = fresh_name(&meta.endpoint_id);
        }
        if meta.os.trim().is_empty() {
            meta.os = detect_os();
        }
        // Re-detect form factor on load (not user-editable yet) so older
        // Linux/Windows installs that were hard-coded as "desktop" self-heal.
        meta.device_type = opts
            .device_type
            .clone()
            .unwrap_or_else(default_device_type);
        meta
    } else {
        let name = fresh_name(&endpoint_id);
        DeviceMetaFile::new(
            endpoint_id,
            name,
            opts.device_type.clone().unwrap_or_else(default_device_type),
        )
    };

    meta.migrate();
    DeviceIdentity::write_meta(&meta_path, &meta)?;

    let initial_info = DeviceInfo {
        endpoint_id: HEXLOWER.encode(secret.public().as_bytes()),
        display_name: meta.display_name.clone(),
        device_type: meta.device_type.clone(),
        os: meta.os.clone(),
    };
    let (info_tx, _) = tokio::sync::watch::channel(initial_info);

    Ok(DeviceIdentity {
        secret_key: secret,
        meta: RwLock::new(meta),
        meta_path,
        info_tx,
        identity_rotated,
        previous_endpoint_id,
    })
}

/// Serializable paired device for the frontend, including ephemeral presence.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairedDeviceInfo {
    pub endpoint_id: String,
    pub display_name: String,
    pub device_type: String,
    pub os: String,
    pub paired_at: u64,
    pub last_seen_at: u64,
    #[serde(default)]
    pub relay_url: Option<String>,
    #[serde(default)]
    pub pairing_status: PairingStatus,
    #[serde(default)]
    pub trusted: bool,
    pub online: bool,
}

impl PairedDeviceInfo {
    pub fn from_device(device: PairedDevice, online: bool) -> Self {
        Self {
            endpoint_id: device.endpoint_id,
            display_name: device.display_name,
            device_type: device.device_type,
            os: device.os,
            paired_at: device.paired_at,
            last_seen_at: device.last_seen_at,
            relay_url: device.relay_url,
            pairing_status: device.pairing_status,
            trusted: device.trusted,
            online,
        }
    }
}

/// Online/total counts across *actively* paired devices, for the tray summary.
/// Peers that unpaired remotely — or whose local identity went stale — are
/// excluded from both counts: the tray must not advertise a device the user
/// cannot actually reach.
pub fn presence_summary(devices: &[PairedDeviceInfo]) -> (usize, usize) {
    let active = devices.iter().filter(|d| d.pairing_status.is_active());
    let total = active.clone().count();
    let online = active.filter(|d| d.online).count();
    (online, total)
}

/// Serializable device info for the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceInfo {
    pub endpoint_id: String,
    pub display_name: String,
    pub device_type: String,
    pub os: String,
}

impl From<&DeviceIdentity> for DeviceInfo {
    fn from(id: &DeviceIdentity) -> Self {
        Self {
            endpoint_id: id.endpoint_id(),
            display_name: id.display_name(),
            device_type: id.device_type(),
            os: id.os(),
        }
    }
}

#[cfg(test)]
mod presence_summary_tests {
    use super::*;
    use protocol::identity::PairingStatus;

    fn info(endpoint_id: &str, online: bool, status: PairingStatus) -> PairedDeviceInfo {
        PairedDeviceInfo {
            endpoint_id: endpoint_id.to_string(),
            display_name: "Device".to_string(),
            device_type: "laptop".to_string(),
            os: "macos".to_string(),
            paired_at: 0,
            last_seen_at: 0,
            relay_url: None,
            pairing_status: status,
            trusted: false,
            online,
        }
    }

    #[test]
    fn counts_only_actively_paired_devices() {
        let devices = vec![
            info("a", true, PairingStatus::Active),
            info("b", false, PairingStatus::Active),
            info("c", true, PairingStatus::Active),
        ];
        assert_eq!(presence_summary(&devices), (2, 3));
    }

    #[test]
    fn excludes_inactive_pairings_from_both_counts() {
        // An unpaired-remotely peer must not be advertised in the tray, even
        // if a stale presence entry still says it is online.
        let devices = vec![
            info("a", true, PairingStatus::Active),
            info("b", true, PairingStatus::UnpairedRemotely),
            info("c", false, PairingStatus::StaleLocalIdentity),
        ];
        assert_eq!(presence_summary(&devices), (1, 1));
    }

    #[test]
    fn empty_list_is_zero_of_zero() {
        assert_eq!(presence_summary(&[]), (0, 0));
    }
}

#[cfg(test)]
mod trust_flag_tests {
    use super::{PairedDeviceInfo, PairedDeviceStore};
    use protocol::identity::{PairedDevice, PairingStatus};

    fn device(endpoint_id: &str) -> PairedDevice {
        PairedDevice {
            endpoint_id: endpoint_id.to_string(),
            display_name: "Studio Mac".to_string(),
            device_type: "desktop".to_string(),
            os: "macos".to_string(),
            paired_at: 1,
            last_seen_at: 1,
            relay_url: None,
            pairing_status: PairingStatus::Active,
            trusted: false,
            name_is_custom: false,
        }
    }

    #[test]
    fn trust_persists_and_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(device("aaaa")).unwrap();

        let saved = store.trust_paired_device("aaaa", true).unwrap();
        assert!(saved.trusted);

        // A fresh store reads the same file back from disk.
        let reopened = PairedDeviceStore::new(dir.path());
        assert!(reopened.get("aaaa").unwrap().unwrap().trusted);
    }

    #[test]
    fn set_relay_url_replaces_the_hint_for_known_devices_only() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(device("aaaa")).unwrap();

        assert!(store.set_relay_url("AAAA", "https://relay.one/").unwrap());
        assert!(!store.set_relay_url("aaaa", "https://relay.one/").unwrap());
        assert!(store.set_relay_url("aaaa", "https://relay.two/").unwrap());
        assert_eq!(
            store.get("aaaa").unwrap().unwrap().relay_url.as_deref(),
            Some("https://relay.two/")
        );

        assert!(!store.set_relay_url("missing", "https://relay.one/").unwrap());
        assert!(store.get("missing").unwrap().is_none());
    }

    #[test]
    fn trusting_an_unknown_device_errors() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        assert!(store.trust_paired_device("missing", true).is_err());
    }

    #[test]
    fn remember_preserves_trust_on_an_existing_row() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(device("aaaa")).unwrap();
        store.trust_paired_device("aaaa", true).unwrap();

        // Re-pairing or a presence refresh must not silently untrust.
        let mut refreshed = device("aaaa");
        refreshed.display_name = "Renamed".to_string();
        refreshed.last_seen_at = 99;
        store.remember(refreshed).unwrap();

        let stored = store.get("aaaa").unwrap().unwrap();
        assert!(stored.trusted);
        assert_eq!(stored.display_name, "Renamed");
    }

    #[test]
    fn forget_drops_trust_with_the_pairing() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(device("aaaa")).unwrap();
        store.trust_paired_device("aaaa", true).unwrap();

        store.forget("aaaa").unwrap();
        assert!(store.get("aaaa").unwrap().is_none());

        // Re-pairing the same peer starts untrusted.
        store.remember(device("aaaa")).unwrap();
        assert!(!store.get("aaaa").unwrap().unwrap().trusted);
    }

    #[test]
    fn legacy_file_without_the_field_reads_as_untrusted() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("paired-devices.json"),
            r#"{"devices":[{"endpoint_id":"aaaa","display_name":"Old","device_type":"laptop","os":"linux","paired_at":1,"last_seen_at":2}]}"#,
        )
        .unwrap();

        let store = PairedDeviceStore::new(dir.path());
        let stored = store.get("aaaa").unwrap().unwrap();
        assert!(!stored.trusted);
        assert_eq!(stored.display_name, "Old");
    }

    #[test]
    fn paired_device_info_carries_trust_to_the_frontend() {
        let mut d = device("aaaa");
        d.trusted = true;
        assert!(PairedDeviceInfo::from_device(d, true).trusted);
    }
}

#[cfg(test)]
mod identity_options_tests {
    use super::*;

    #[test]
    fn pinned_device_type_and_default_name_survive_reload() {
        let dir = tempfile::tempdir().unwrap();
        let opts = IdentityOptions {
            honor_env_secret: false,
            device_type: Some("agent".into()),
            default_display_name: Some("Box Agent".into()),
        };
        let first = load_or_create_identity_with(dir.path(), &opts).unwrap();
        assert_eq!(first.device_type(), "agent");
        assert_eq!(first.display_name(), "Box Agent");
        let again = load_or_create_identity_with(dir.path(), &opts).unwrap();
        assert_eq!(again.device_type(), "agent");
        assert_eq!(again.endpoint_id(), first.endpoint_id());
    }
}

#[cfg(test)]
mod heal_identity_tests {
    use super::{needs_identity_heal, PairedDeviceStore};
    use protocol::identity::{PairedDevice, PairingStatus};

    const ID: &str = "cd409d03701cc2f99532ef05bcb8aa015ce324c3b764145e4d458b3ecc5ce89a";

    fn fallback() -> PairedDevice {
        PairedDevice {
            endpoint_id: ID.to_string(),
            display_name: "cd409d03".to_string(),
            device_type: "laptop".to_string(),
            os: String::new(),
            paired_at: 1,
            last_seen_at: 1,
            relay_url: None,
            pairing_status: PairingStatus::Active,
            trusted: true,
            name_is_custom: false,
        }
    }

    #[test]
    fn fills_fallback_name_type_and_os() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(fallback()).unwrap();
        assert!(needs_identity_heal(&store.get(ID).unwrap().unwrap()));

        let d = store
            .heal_identity(ID, "A agent", "agent", "macos")
            .unwrap()
            .expect("changed");
        assert_eq!(d.display_name, "A agent");
        assert_eq!((d.device_type.as_str(), d.os.as_str()), ("agent", "macos"));
        assert!(d.trusted, "trust untouched");
        assert!(!needs_identity_heal(&d));
        assert!(store
            .heal_identity(ID, "A agent", "agent", "macos")
            .unwrap()
            .is_none());
    }

    #[test]
    fn never_overwrites_a_real_name() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(fallback()).unwrap();
        store.rename(ID, "My renamed box").unwrap();

        let d = store
            .heal_identity(ID, "A agent", "agent", "macos")
            .unwrap()
            .expect("os still filled");
        assert_eq!(d.display_name, "My renamed box");
        assert_eq!(d.os, "macos");
    }

    #[test]
    fn never_overwrites_custom_name_matching_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(fallback()).unwrap();
        store.rename(ID, "cd409d03").unwrap();

        let d = store
            .heal_identity(ID, "A agent", "agent", "macos")
            .unwrap()
            .expect("os still filled");
        assert_eq!(d.display_name, "cd409d03");
        assert!(d.name_is_custom);
        assert_eq!(d.os, "macos");
        assert!(!needs_identity_heal(&d));
        assert!(store
            .heal_identity(ID, "Another name", "agent", "macos")
            .unwrap()
            .is_none());
    }

    #[test]
    fn unknown_device_is_a_no_op() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        assert!(store
            .heal_identity(ID, "x", "agent", "macos")
            .unwrap()
            .is_none());
    }
}

#[cfg(test)]
mod remote_identity_update_tests {
    use super::{load_or_create_identity_with, IdentityOptions, PairedDeviceStore};
    use protocol::identity::{PairedDevice, PairingStatus};

    const ID: &str = "cd409d03701cc2f99532ef05bcb8aa015ce324c3b764145e4d458b3ecc5ce89a";

    fn paired_device(name: &str) -> PairedDevice {
        PairedDevice {
            endpoint_id: ID.to_string(),
            display_name: name.to_string(),
            device_type: "laptop".to_string(),
            os: "macos".to_string(),
            paired_at: 1,
            last_seen_at: 1,
            relay_url: None,
            pairing_status: PairingStatus::Active,
            trusted: true,
            name_is_custom: false,
        }
    }

    #[test]
    fn updates_name_type_and_os_and_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(paired_device("Old Name")).unwrap();

        let updated = store
            .update_remote_identity(ID, "  New Name  ", "desktop", "linux")
            .unwrap()
            .expect("should update");
        assert_eq!(updated.display_name, "New Name");
        assert_eq!(updated.device_type, "desktop");
        assert_eq!(updated.os, "linux");
        assert!(updated.trusted, "trust flag preserved");
        assert!(!updated.name_is_custom);

        // Identical update is a no-op.
        assert!(store
            .update_remote_identity(ID, "New Name", "desktop", "linux")
            .unwrap()
            .is_none());
    }

    #[test]
    fn respects_local_custom_nickname() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(paired_device("Original")).unwrap();

        let renamed = store.rename(ID, "My Custom Nickname").unwrap();
        assert!(renamed.name_is_custom);

        // Remote name change must not overwrite the local nickname.
        assert!(store
            .update_remote_identity(ID, "Peer New Name", "laptop", "macos")
            .unwrap()
            .is_none());
        assert_eq!(
            store.get(ID).unwrap().unwrap().display_name,
            "My Custom Nickname"
        );

        // Non-name metadata (e.g. OS) can still update without touching the nickname.
        let updated = store
            .update_remote_identity(ID, "Peer New Name", "desktop", "linux")
            .unwrap()
            .expect("os/device_type should still update");
        assert_eq!(updated.display_name, "My Custom Nickname");
        assert_eq!(updated.device_type, "desktop");
        assert_eq!(updated.os, "linux");
    }

    #[test]
    fn ignores_invalid_names_and_unknown_devices() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(paired_device("Valid")).unwrap();

        assert!(store
            .update_remote_identity(ID, "   ", "laptop", "macos")
            .unwrap()
            .is_none());
        let too_long = "a".repeat(100);
        assert!(store
            .update_remote_identity(ID, &too_long, "laptop", "macos")
            .unwrap()
            .is_none());
        assert_eq!(store.get(ID).unwrap().unwrap().display_name, "Valid");

        assert!(store
            .update_remote_identity("missing", "Other", "laptop", "macos")
            .unwrap()
            .is_none());
    }

    #[test]
    fn ignores_inactive_pairings() {
        let dir = tempfile::tempdir().unwrap();
        let store = PairedDeviceStore::new(dir.path());
        store.remember(paired_device("Original")).unwrap();
        store.mark_unpaired_remotely(ID).unwrap();

        assert!(store
            .update_remote_identity(ID, "New Name", "desktop", "linux")
            .unwrap()
            .is_none());
        let stored = store.get(ID).unwrap().unwrap();
        assert_eq!(stored.display_name, "Original");
        assert_eq!(stored.device_type, "laptop");
        assert_eq!(stored.os, "macos");
    }

    #[test]
    fn watch_info_notifies_on_set_display_name() {
        let dir = tempfile::tempdir().unwrap();
        let opts = IdentityOptions {
            honor_env_secret: false,
            device_type: Some("laptop".into()),
            default_display_name: Some("Initial".into()),
        };
        let identity = load_or_create_identity_with(dir.path(), &opts).unwrap();

        // Renaming before any subscriber exists must still update the channel.
        identity.set_display_name("Renamed Before Watch").unwrap();

        let mut rx = identity.watch_info();
        assert_eq!(rx.borrow_and_update().display_name, "Renamed Before Watch");

        identity.set_display_name("Renamed").unwrap();
        assert!(rx.has_changed().unwrap());
        assert_eq!(rx.borrow_and_update().display_name, "Renamed");
    }
}
