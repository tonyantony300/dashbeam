use serde::{Deserialize, Serialize};

/// Public device metadata persisted on disk (no secret key).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceMetaFile {
    pub version: u32,
    pub endpoint_id: String,
    pub display_name: String,
    /// Form factor: `laptop` | `desktop` | `phone` | `tablet` | `unknown`.
    pub device_type: String,
    /// OS family: `macos` | `windows` | `linux` | `ios` | `android` | …
    #[serde(default)]
    pub os: String,
    pub created_at: u64,
    /// True once the user has set a custom display name.
    #[serde(default)]
    pub name_is_custom: bool,
}

impl DeviceMetaFile {
    pub const VERSION: u32 = 2;
    pub const MAX_DISPLAY_NAME_CHARS: usize = 64;

    pub fn new(endpoint_id: String, display_name: String, device_type: String) -> Self {
        Self {
            version: Self::VERSION,
            endpoint_id,
            display_name,
            device_type,
            os: detect_os(),
            created_at: unix_now_ms(),
            name_is_custom: false,
        }
    }

    /// Fill missing fields on older `device.json` files.
    pub fn migrate(&mut self) {
        if self.os.trim().is_empty() {
            self.os = detect_os();
        }
        if self.device_type.trim().is_empty() {
            self.device_type = default_device_type();
        }
        if self.version < Self::VERSION {
            self.version = Self::VERSION;
        }
    }
}

/// Pairing relationship status for a stored remote device.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum PairingStatus {
    #[default]
    Active,
    UnpairedRemotely,
    /// Local endpoint identity changed; peers still have the previous endpoint id.
    StaleLocalIdentity,
}

impl PairingStatus {
    pub fn is_active(self) -> bool {
        matches!(self, Self::Active)
    }

    /// Devices that should keep outbound presence loops and allowlist entries.
    pub fn is_connectable(self) -> bool {
        matches!(self, Self::Active | Self::StaleLocalIdentity)
    }
}

/// Paired remote device record (persisted).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PairedDevice {
    pub endpoint_id: String,
    pub display_name: String,
    pub device_type: String,
    #[serde(default)]
    pub os: String,
    pub paired_at: u64,
    pub last_seen_at: u64,
    /// Relay URL last known for this peer (from pairing ticket or discovery).
    #[serde(default)]
    pub relay_url: Option<String>,
    #[serde(default)]
    pub pairing_status: PairingStatus,
    #[serde(default)]
    pub trusted: bool,
    /// True once the local user explicitly renamed this paired device.
    /// Remote identity updates will not overwrite a locally customized name.
    #[serde(default)]
    pub name_is_custom: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PairedDeviceList {
    pub devices: Vec<PairedDevice>,
}

pub fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn detect_os() -> String {
    match std::env::consts::OS {
        "macos" => "macos".to_string(),
        "windows" => "windows".to_string(),
        "linux" => "linux".to_string(),
        "ios" => "ios".to_string(),
        "android" => "android".to_string(),
        other => other.to_string(),
    }
}

/// True when the stored name is a generic auto fallback the user never chose.
pub fn is_placeholder_display_name(name: &str) -> bool {
    let trimmed = name.trim();
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("dashbeam")
        || trimmed.eq_ignore_ascii_case("dashbeam device")
        || trimmed.eq_ignore_ascii_case("android phone")
        || trimmed.eq_ignore_ascii_case("android tablet")
}

pub fn default_display_name() -> String {
    #[cfg(target_os = "android")]
    if let Some(name) = android_default_display_name() {
        return name;
    }

    let raw = std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .unwrap_or_else(|_| {
            if cfg!(target_os = "android") {
                "Android Phone".to_string()
            } else {
                "DashBeam Device".to_string()
            }
        });
    let trimmed = raw.trim_end_matches(".local").trim();
    if trimmed.is_empty() {
        if cfg!(target_os = "android") {
            "Android Phone".to_string()
        } else {
            "DashBeam Device".to_string()
        }
    } else {
        trimmed.to_string()
    }
}

#[cfg(target_os = "android")]
fn android_default_display_name() -> Option<String> {
    // Prefer the user-facing marketed name when OEMs expose it.
    for key in [
        "ro.product.marketname",
        "ro.product.model",
        "ro.product.name",
        "net.hostname",
    ] {
        if let Some(value) = android_getprop(key) {
            let trimmed = value.trim();
            if !trimmed.is_empty() && !is_placeholder_display_name(trimmed) {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

#[cfg(target_os = "android")]
fn android_getprop(key: &str) -> Option<String> {
    let output = std::process::Command::new("getprop").arg(key).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Marketing name for an Apple `hw.machine` id such as `iPhone16,1`. Any iPad
/// is just "iPad"; unknown iPhones return `None`.
pub fn apple_device_model_name(machine: &str) -> Option<&'static str> {
    let machine = machine.trim();
    if machine.starts_with("iPad") {
        return Some("iPad");
    }
    Some(match machine {
        "iPhone10,1" | "iPhone10,4" => "iPhone 8",
        "iPhone10,2" | "iPhone10,5" => "iPhone 8 Plus",
        "iPhone10,3" | "iPhone10,6" => "iPhone X",
        "iPhone11,2" => "iPhone XS",
        "iPhone11,4" | "iPhone11,6" => "iPhone XS Max",
        "iPhone11,8" => "iPhone XR",
        "iPhone12,1" => "iPhone 11",
        "iPhone12,3" => "iPhone 11 Pro",
        "iPhone12,5" => "iPhone 11 Pro Max",
        "iPhone12,8" => "iPhone SE",
        "iPhone13,1" => "iPhone 12 mini",
        "iPhone13,2" => "iPhone 12",
        "iPhone13,3" => "iPhone 12 Pro",
        "iPhone13,4" => "iPhone 12 Pro Max",
        "iPhone14,2" => "iPhone 13 Pro",
        "iPhone14,3" => "iPhone 13 Pro Max",
        "iPhone14,4" => "iPhone 13 mini",
        "iPhone14,5" => "iPhone 13",
        "iPhone14,6" => "iPhone SE",
        "iPhone14,7" => "iPhone 14",
        "iPhone14,8" => "iPhone 14 Plus",
        "iPhone15,2" => "iPhone 14 Pro",
        "iPhone15,3" => "iPhone 14 Pro Max",
        "iPhone15,4" => "iPhone 15",
        "iPhone15,5" => "iPhone 15 Plus",
        "iPhone16,1" => "iPhone 15 Pro",
        "iPhone16,2" => "iPhone 15 Pro Max",
        "iPhone17,1" => "iPhone 16 Pro",
        "iPhone17,2" => "iPhone 16 Pro Max",
        "iPhone17,3" => "iPhone 16",
        "iPhone17,4" => "iPhone 16 Plus",
        "iPhone17,5" => "iPhone 16e",
        "iPhone18,1" => "iPhone 17 Pro",
        "iPhone18,2" => "iPhone 17 Pro Max",
        "iPhone18,3" => "iPhone 17",
        "iPhone18,4" => "iPhone Air",
        _ => return None,
    })
}

/// Default name on iOS, which hides the user-assigned device name: the model
/// plus the first group of the verification code, so two iPhones of the same
/// model still look different. `machine` is `hw.machine`.
pub fn ios_default_display_name(machine: &str, endpoint_id_hex: &str) -> String {
    let model = apple_device_model_name(machine).unwrap_or("iPhone");
    let code =
        short_fingerprint(endpoint_id_hex).and_then(|fp| fp.split('-').next().map(str::to_string));
    match code {
        Some(code) => format!("{model} ({code})"),
        None => model.to_string(),
    }
}

pub fn default_device_type() -> String {
    if cfg!(any(target_os = "ios", target_os = "android")) {
        "phone".to_string()
    } else if cfg!(target_os = "macos") {
        detect_macos_device_type().unwrap_or_else(|| "laptop".to_string())
    } else if cfg!(target_os = "linux") {
        detect_linux_device_type().unwrap_or_else(|| "desktop".to_string())
    } else if cfg!(target_os = "windows") {
        detect_windows_device_type().unwrap_or_else(|| "desktop".to_string())
    } else {
        "desktop".to_string()
    }
}

/// Classify a Mac from `hw.model` when the identifier is unambiguous.
///
/// Returns `None` for Apple Silicon `Mac##,#` IDs that need a battery check.
pub fn device_type_from_mac_model(model: &str) -> Option<&'static str> {
    let lower = model.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    // MacBook, MacBookAir, MacBookPro — and any future *Book* marketing name.
    if lower.contains("book") {
        return Some("laptop");
    }
    if lower.starts_with("imac")
        || lower.starts_with("macmini")
        || lower.starts_with("macpro")
        || lower.starts_with("macstudio")
    {
        return Some("desktop");
    }
    None
}

#[cfg(target_os = "macos")]
fn detect_macos_device_type() -> Option<String> {
    if let Some(model) = macos_hw_model() {
        if let Some(kind) = device_type_from_mac_model(&model) {
            return Some(kind.to_string());
        }
    }
    // Ambiguous Mac##,# IDs (and missing sysctl): use internal battery.
    macos_has_internal_battery().map(|has_battery| {
        if has_battery {
            "laptop".to_string()
        } else {
            "desktop".to_string()
        }
    })
}

#[cfg(not(target_os = "macos"))]
fn detect_macos_device_type() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn macos_hw_model() -> Option<String> {
    let output = std::process::Command::new("sysctl")
        .args(["-n", "hw.model"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let model = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if model.is_empty() {
        None
    } else {
        Some(model)
    }
}

#[cfg(target_os = "macos")]
fn macos_has_internal_battery() -> Option<bool> {
    let output = std::process::Command::new("pmset")
        .args(["-g", "batt"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    Some(text.contains("InternalBattery"))
}

/// Map SMBIOS chassis type codes to a form-factor string.
///
/// See [SMBIOS Reference Specification](https://www.dmtf.org/standards/smbios) —
/// System Enclosure or Chassis Types.
pub fn device_type_from_chassis(chassis: u32) -> Option<&'static str> {
    match chassis {
        // Portable / Laptop / Notebook / Sub Notebook / Convertible
        8 | 9 | 10 | 14 | 31 => Some("laptop"),
        // Tablet / Detachable
        30 | 32 => Some("tablet"),
        // Hand Held
        11 => Some("phone"),
        // Desktop, towers, AIO, server/blade, mini PC, etc.
        3 | 4 | 5 | 6 | 7 | 13 | 15 | 16 | 17 | 23 | 24 | 28 | 29 | 34 | 35 | 36 => {
            Some("desktop")
        }
        _ => None,
    }
}

#[cfg(target_os = "linux")]
fn detect_linux_device_type() -> Option<String> {
    let raw = std::fs::read_to_string("/sys/class/dmi/id/chassis_type").ok()?;
    let chassis = raw.trim().parse::<u32>().ok()?;
    device_type_from_chassis(chassis).map(str::to_string)
}

#[cfg(not(target_os = "linux"))]
fn detect_linux_device_type() -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
fn detect_windows_device_type() -> Option<String> {
    // SMBIOS chassis via WMI needs a process spawn; battery presence is instant
    // and correctly separates almost all laptops from desktops.
    windows_has_system_battery().map(|has_battery| {
        if has_battery {
            "laptop".to_string()
        } else {
            "desktop".to_string()
        }
    })
}

#[cfg(not(target_os = "windows"))]
fn detect_windows_device_type() -> Option<String> {
    None
}

/// `BatteryFlag` bit for "no system battery" from `SYSTEM_POWER_STATUS`.
#[cfg(target_os = "windows")]
const BATTERY_FLAG_NO_BATTERY: u8 = 128;

#[cfg(target_os = "windows")]
fn windows_has_system_battery() -> Option<bool> {
    #[repr(C)]
    struct SystemPowerStatus {
        ac_line_status: u8,
        battery_flag: u8,
        battery_life_percent: u8,
        system_status_flag: u8,
        battery_life_time: u32,
        battery_full_life_time: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetSystemPowerStatus(status: *mut SystemPowerStatus) -> i32;
    }

    let mut status = SystemPowerStatus {
        ac_line_status: 0,
        battery_flag: 0,
        battery_life_percent: 0,
        system_status_flag: 0,
        battery_life_time: 0,
        battery_full_life_time: 0,
    };
    // SAFETY: status is a valid writable SYSTEM_POWER_STATUS.
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok == 0 {
        return None;
    }
    Some(status.battery_flag & BATTERY_FLAG_NO_BATTERY == 0)
}

#[cfg(test)]
mod tests {
    use super::{
        device_type_from_chassis, device_type_from_mac_model, is_placeholder_display_name,
    };

    #[test]
    fn chassis_maps_laptops_and_desktops() {
        assert_eq!(device_type_from_chassis(9), Some("laptop"));
        assert_eq!(device_type_from_chassis(10), Some("laptop"));
        assert_eq!(device_type_from_chassis(14), Some("laptop"));
        assert_eq!(device_type_from_chassis(31), Some("laptop"));
        assert_eq!(device_type_from_chassis(3), Some("desktop"));
        assert_eq!(device_type_from_chassis(7), Some("desktop"));
        assert_eq!(device_type_from_chassis(13), Some("desktop"));
        assert_eq!(device_type_from_chassis(35), Some("desktop"));
        assert_eq!(device_type_from_chassis(30), Some("tablet"));
        assert_eq!(device_type_from_chassis(2), None);
    }

    #[test]
    fn mac_model_maps_clear_identifiers() {
        assert_eq!(device_type_from_mac_model("MacBookAir10,1"), Some("laptop"));
        assert_eq!(device_type_from_mac_model("MacBookPro18,3"), Some("laptop"));
        assert_eq!(device_type_from_mac_model("iMac21,1"), Some("desktop"));
        assert_eq!(device_type_from_mac_model("Macmini9,1"), Some("desktop"));
        assert_eq!(device_type_from_mac_model("MacPro7,1"), Some("desktop"));
        assert_eq!(device_type_from_mac_model("Mac13,1"), None); // ambiguous; needs battery
        assert_eq!(device_type_from_mac_model("Mac14,7"), None);
    }

    #[test]
    fn placeholder_display_names() {
        assert!(is_placeholder_display_name(""));
        assert!(is_placeholder_display_name("  "));
        assert!(is_placeholder_display_name("dashbeam"));
        assert!(is_placeholder_display_name("DashBeam Device"));
        assert!(is_placeholder_display_name("Android Phone"));
        assert!(is_placeholder_display_name("Android Tablet"));
        assert!(!is_placeholder_display_name("Pixel 8"));
        assert!(!is_placeholder_display_name("Tony's phone"));
    }
}

#[cfg(test)]
mod ios_name_tests {
    use super::{apple_device_model_name, ios_default_display_name};

    #[test]
    fn maps_known_iphones_and_any_ipad() {
        assert_eq!(apple_device_model_name("iPhone16,1"), Some("iPhone 15 Pro"));
        assert_eq!(apple_device_model_name("iPhone14,6"), Some("iPhone SE"));
        assert_eq!(apple_device_model_name("iPad13,4"), Some("iPad"));
        assert_eq!(apple_device_model_name("iPhone99,9"), None);
        assert_eq!(apple_device_model_name("arm64"), None);
    }

    #[test]
    fn appends_first_verification_code_group() {
        let id = "00".repeat(32);
        assert_eq!(
            ios_default_display_name("iPhone16,1", &id),
            "iPhone 15 Pro (AAAA)"
        );
        assert_eq!(ios_default_display_name("iPhone99,9", &id), "iPhone (AAAA)");
        assert_eq!(ios_default_display_name("iPad7,5", &id), "iPad (AAAA)");
    }

    #[test]
    fn same_model_different_keys_differ() {
        let a = ios_default_display_name("iPhone16,1", &"00".repeat(32));
        let b = ios_default_display_name("iPhone16,1", &format!("ff{}", "00".repeat(31)));
        assert_ne!(a, b);
    }

    #[test]
    fn bad_endpoint_id_drops_the_suffix() {
        assert_eq!(
            ios_default_display_name("iPhone16,1", "nope"),
            "iPhone 15 Pro"
        );
    }
}

#[cfg(test)]
mod fingerprint_tests {
    use super::short_fingerprint;

    #[test]
    fn formats_as_three_groups_of_four() {
        let id = "00".repeat(32);
        assert_eq!(short_fingerprint(&id).unwrap(), "AAAA-AAAA-AAAA");
    }

    #[test]
    fn is_uppercase_base32_and_grouped() {
        let id = "ff".repeat(32);
        let fp = short_fingerprint(&id).unwrap();
        assert_eq!(fp.len(), 14, "12 chars plus 2 dashes");
        assert_eq!(fp.matches('-').count(), 2);
        assert!(
            fp.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-'),
            "base32 alphabet is A-Z and 2-7: {fp}"
        );
    }

    #[test]
    fn is_deterministic() {
        let id = "a1b2c3d4".repeat(8);
        assert_eq!(short_fingerprint(&id), short_fingerprint(&id));
    }

    #[test]
    fn distinct_keys_give_distinct_fingerprints() {
        // Vary an EARLY byte: the fingerprint is the first 60 bits, so keys
        // differing only late collide by construction.
        let a = "00".repeat(32);
        let b = format!("01{}", "00".repeat(31));
        assert_ne!(short_fingerprint(&a), short_fingerprint(&b));
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(short_fingerprint(&"00".repeat(16)), None);
        assert_eq!(short_fingerprint(&"00".repeat(64)), None);
    }

    #[test]
    fn rejects_non_hex() {
        assert_eq!(short_fingerprint(&"zz".repeat(32)), None);
    }

    #[test]
    fn tolerates_surrounding_whitespace() {
        let id = format!("  {}  ", "00".repeat(32));
        assert_eq!(short_fingerprint(&id).unwrap(), "AAAA-AAAA-AAAA");
    }
}

/// Human-comparable fingerprint of an endpoint id, shown on both screens when
/// two devices first meet. iroh's TLS binds the connection to the peer's public
/// key, so a matching fingerprint proves who you're talking to; display names
/// are spoofable, this isn't.
///
/// 12 base32 chars = 60 bits. No hashing needed: truncating a uniform public key
/// stays uniform, and it isn't secret. `None` for a non-64-char-hex id.
pub fn short_fingerprint(endpoint_id_hex: &str) -> Option<String> {
    let bytes = data_encoding::HEXLOWER_PERMISSIVE
        .decode(endpoint_id_hex.trim().as_bytes())
        .ok()?;
    if bytes.len() != 32 {
        return None;
    }
    let encoded = data_encoding::BASE32_NOPAD.encode(&bytes);
    let grouped = encoded
        .as_bytes()
        .iter()
        .take(12)
        .collect::<Vec<_>>()
        .chunks(4)
        .map(|chunk| chunk.iter().map(|b| **b as char).collect::<String>())
        .collect::<Vec<_>>()
        .join("-");
    Some(grouped)
}

/// The lowercase hex form of an endpoint id given as hex or base32, which is
/// what stores and tickets use. `None` if it isn't a valid id.
pub fn canonical_endpoint_id(id: &str) -> Option<String> {
    id.trim()
        .parse::<iroh::EndpointId>()
        .ok()
        .map(|k| k.to_string())
}

pub fn normalize_display_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Device name cannot be empty".to_string());
    }
    if trimmed.chars().count() > DeviceMetaFile::MAX_DISPLAY_NAME_CHARS {
        return Err(format!(
            "Device name must be at most {} characters",
            DeviceMetaFile::MAX_DISPLAY_NAME_CHARS
        ));
    }
    Ok(trimmed.to_string())
}

/// Characters that are illegal in a Windows path component, or that would split
/// a path on any platform.
const FORBIDDEN_FOLDER_CHARS: [char; 9] = ['/', '\\', ':', '<', '>', '"', '|', '?', '*'];

/// Windows reserved device names. Reserved with or without an extension.
const RESERVED_FOLDER_NAMES: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Longest per-device folder name, in characters.
const MAX_FOLDER_NAME_CHARS: usize = 64;

/// Turn a peer-supplied device name into one safe path component.
///
/// Names of files *inside* a received collection already go through
/// `validate_path_component` in the native export path. The per-device folder is
/// the one component that does not, and `normalize_display_name` only trims and
/// length-caps, so a peer calling itself `../../..` would otherwise pick a
/// directory outside the download folder.
///
/// Returns `fallback` when nothing usable survives.
pub fn sanitize_folder_name(name: &str, fallback: &str) -> String {
    // Leading dots hide the folder on Unix; trailing dots and spaces are
    // rejected by Windows. Trimming both ends also collapses `.` and `..`.
    fn trim_edges(value: &str) -> &str {
        value.trim_matches(|c: char| c == '.' || c.is_whitespace())
    }

    let stripped: String = name
        .chars()
        .filter(|c| !c.is_control() && !FORBIDDEN_FOLDER_CHARS.contains(c))
        .collect();

    let truncated: String = trim_edges(&stripped)
        .chars()
        .take(MAX_FOLDER_NAME_CHARS)
        .collect();
    let cleaned = trim_edges(&truncated);

    if cleaned.is_empty() {
        return fallback.to_string();
    }

    let stem = cleaned.split('.').next().unwrap_or(cleaned);
    if RESERVED_FOLDER_NAMES
        .iter()
        .any(|reserved| stem.eq_ignore_ascii_case(reserved))
    {
        return fallback.to_string();
    }

    cleaned.to_string()
}

#[cfg(test)]
mod folder_name_tests {
    use super::sanitize_folder_name;

    #[test]
    fn keeps_ordinary_names() {
        assert_eq!(
            sanitize_folder_name("Tony's MacBook", "fb"),
            "Tony's MacBook"
        );
        assert_eq!(sanitize_folder_name("  Studio Mac  ", "fb"), "Studio Mac");
        assert_eq!(sanitize_folder_name("\u{65e5}\u{672c}\u{8a9e}", "fb"), "\u{65e5}\u{672c}\u{8a9e}");
    }

    #[test]
    fn blocks_traversal_and_separators() {
        assert_eq!(sanitize_folder_name("..", "fb"), "fb");
        assert_eq!(sanitize_folder_name(".", "fb"), "fb");
        assert_eq!(sanitize_folder_name("../../etc", "fb"), "etc");
        assert_eq!(sanitize_folder_name("a/b", "fb"), "ab");
        assert_eq!(sanitize_folder_name("a\\b", "fb"), "ab");
        assert_eq!(sanitize_folder_name("C:\\Users", "fb"), "CUsers");
    }

    #[test]
    fn strips_control_and_windows_illegal_characters() {
        assert_eq!(sanitize_folder_name("Dev\u{7}ice", "fb"), "Device");
        assert_eq!(sanitize_folder_name("Dev\0ice", "fb"), "Device");
        assert_eq!(sanitize_folder_name("a<b>c\"d|e?f*g", "fb"), "abcdefg");
    }

    #[test]
    fn rejects_windows_reserved_names() {
        assert_eq!(sanitize_folder_name("CON", "fb"), "fb");
        assert_eq!(sanitize_folder_name("con", "fb"), "fb");
        assert_eq!(sanitize_folder_name("nul.txt", "fb"), "fb");
        assert_eq!(sanitize_folder_name("COM9", "fb"), "fb");
        assert_eq!(sanitize_folder_name("LPT1.tar.gz", "fb"), "fb");
        // Reserved only on its own, never as a prefix.
        assert_eq!(sanitize_folder_name("Console", "fb"), "Console");
    }

    #[test]
    fn trims_windows_invalid_trailing_characters() {
        assert_eq!(sanitize_folder_name("Laptop.", "fb"), "Laptop");
        assert_eq!(sanitize_folder_name("Laptop ", "fb"), "Laptop");
        assert_eq!(sanitize_folder_name("...", "fb"), "fb");
    }

    #[test]
    fn falls_back_on_empty_input() {
        assert_eq!(sanitize_folder_name("", "fb"), "fb");
        assert_eq!(sanitize_folder_name("   ", "fb"), "fb");
        assert_eq!(sanitize_folder_name("///", "fb"), "fb");
    }

    #[test]
    fn caps_length_on_a_character_boundary() {
        let long = "\u{e9}".repeat(200);
        assert_eq!(sanitize_folder_name(&long, "fb").chars().count(), 64);
    }
}
