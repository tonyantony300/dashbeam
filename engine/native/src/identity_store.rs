//! Persistent Iroh node identity (`SecretKey`) for desktop and Android.
//!
//! Storage priority:
//! 1. `IROH_SECRET` env var (explicit override; not written to disk)
//! 2. `identity.key` in the app data directory (32 raw bytes, 0600 on Unix)

use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use data_encoding::HEXLOWER;
use iroh::SecretKey;

pub const IDENTITY_KEY_FILE: &str = "identity.key";
const SECRET_LEN: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecretSource {
    EnvVar,
    IdentityFile,
    Generated,
}

#[derive(Debug)]
pub struct SecretLoadOutcome {
    pub secret: SecretKey,
    pub source: SecretSource,
}

pub fn identity_key_path(data_dir: &Path) -> PathBuf {
    data_dir.join(IDENTITY_KEY_FILE)
}

pub fn load_or_create_secret(data_dir: &Path) -> Result<SecretLoadOutcome> {
    load_or_create_secret_with(data_dir, true)
}

/// `honor_env == false` ignores `IROH_SECRET`, so the identity comes only
/// from `identity.key` (the headless agent never borrows another identity).
pub fn load_or_create_secret_with(data_dir: &Path, honor_env: bool) -> Result<SecretLoadOutcome> {
    std::fs::create_dir_all(data_dir).with_context(|| format!("create {}", data_dir.display()))?;

    if honor_env {
        if let Ok(hex) = std::env::var("IROH_SECRET") {
            let secret = parse_secret_hex(&hex)?;

            return Ok(SecretLoadOutcome {
                secret,
                source: SecretSource::EnvVar,
            });
        }
    }

    let file_path = identity_key_path(data_dir);
    if let Some(secret) = read_identity_file(&file_path)? {
        return Ok(SecretLoadOutcome {
            secret,
            source: SecretSource::IdentityFile,
        });
    }

    let secret = SecretKey::generate();
    write_identity_file(&file_path, &secret)?;
    Ok(SecretLoadOutcome {
        secret,
        source: SecretSource::Generated,
    })
}

fn read_identity_file(path: &Path) -> Result<Option<SecretKey>> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    match parse_secret_bytes(&bytes) {
        Ok(secret) => Ok(Some(secret)),
        Err(_err) => {

            Ok(None)
        }
    }
}

fn write_identity_file(path: &Path, secret: &SecretKey) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("key.tmp");
    write_private(&tmp, &secret.to_bytes()).with_context(|| format!("write {}", tmp.display()))?;
    restrict_permissions(&tmp)?;
    std::fs::rename(&tmp, path).with_context(|| format!("rename {}", path.display()))?;
    restrict_permissions(path)?;
    Ok(())
}

/// Creates the file owner-only before any key bytes land in it, whatever the
/// umask or the parent directory's mode.
#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(path);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Creates the file with a DACL for only the current user (and SYSTEM)
/// before any key bytes land in it, instead of inheriting the parent's.
#[cfg(windows)]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::io::Write;
    let _ = std::fs::remove_file(path);
    let mut f = owner_only::create_new(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

#[cfg(not(any(unix, windows)))]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    std::fs::write(path, bytes)
}

#[cfg(windows)]
mod owner_only {
    use std::ffi::OsStr;
    use std::fs::File;
    use std::io;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::io::FromRawHandle;
    use std::path::Path;
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{
        CloseHandle, LocalFree, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, CREATE_NEW, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    fn wide(s: &OsStr) -> Vec<u16> {
        s.encode_wide().chain(Some(0)).collect()
    }

    /// The current user's SID, e.g. `S-1-5-21-...`.
    fn current_user_sid() -> io::Result<String> {
        // SAFETY: every out-pointer is valid for the call, the token buffer is
        // sized by the first query and pointer-aligned, and what the API
        // allocates is freed with LocalFree.
        unsafe {
            let mut token: HANDLE = null_mut();
            if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut len = 0u32;
            GetTokenInformation(token, TokenUser, null_mut(), 0, &mut len);
            let mut buf = vec![0u64; (len as usize).div_ceil(8)];
            let ok = GetTokenInformation(token, TokenUser, buf.as_mut_ptr().cast(), len, &mut len);
            let err = io::Error::last_os_error();
            CloseHandle(token);
            if ok == 0 {
                return Err(err);
            }
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut s: *mut u16 = null_mut();
            if ConvertSidToStringSidW(user.User.Sid, &mut s) == 0 {
                return Err(io::Error::last_os_error());
            }
            let n = (0..).take_while(|&i| *s.add(i) != 0).count();
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(s, n));
            LocalFree(s.cast());
            Ok(sid)
        }
    }

    /// `CREATE_NEW` with a protected DACL: full access for the current user
    /// and SYSTEM, nothing inherited from the parent directory.
    pub fn create_new(path: &Path) -> io::Result<File> {
        let sddl = format!("D:P(A;;FA;;;{})(A;;FA;;;SY)", current_user_sid()?);
        let sddl = wide(OsStr::new(&sddl));
        let path = wide(path.as_os_str());
        // SAFETY: both strings are NUL-terminated UTF-16 that outlive the
        // calls; the descriptor is freed after CreateFileW has copied it.
        unsafe {
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let sa = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let handle = CreateFileW(
                path.as_ptr(),
                GENERIC_WRITE,
                0,
                &sa,
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            );
            let err = io::Error::last_os_error();
            LocalFree(sd);
            if handle == INVALID_HANDLE_VALUE {
                return Err(err);
            }
            Ok(File::from_raw_handle(handle))
        }
    }
}

#[cfg(unix)]
fn restrict_permissions(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
}

/// Windows: `write_private` set the DACL, and the rename keeps it.
#[cfg(not(unix))]
fn restrict_permissions(_path: &Path) -> io::Result<()> {
    Ok(())
}

fn parse_secret_bytes(bytes: &[u8]) -> Result<SecretKey> {
    anyhow::ensure!(
        bytes.len() == SECRET_LEN,
        "identity key must be {} bytes, got {}",
        SECRET_LEN,
        bytes.len()
    );
    let mut arr = [0u8; SECRET_LEN];
    arr.copy_from_slice(bytes);
    Ok(SecretKey::from_bytes(&arr))
}

fn parse_secret_hex(hex: &str) -> Result<SecretKey> {
    let bytes = HEXLOWER
        .decode(hex.trim().as_bytes())
        .context("invalid secret hex")?;
    parse_secret_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn secrets_equal(a: &SecretKey, b: &SecretKey) -> bool {
        a.to_bytes() == b.to_bytes()
    }

    #[test]
    fn identity_file_roundtrip() {
        let dir = TempDir::new().expect("tempdir");
        let secret = SecretKey::generate();
        let path = identity_key_path(dir.path());
        write_identity_file(&path, &secret).expect("write");
        let loaded = read_identity_file(&path)
            .expect("read")
            .expect("some");
        assert!(secrets_equal(&secret, &loaded));
    }

    #[test]
    fn generated_secret_is_stable_across_restarts() {
        let dir = TempDir::new().expect("tempdir");
        let first = load_or_create_secret(dir.path()).expect("first load");
        assert_eq!(first.source, SecretSource::Generated);
        let second = load_or_create_secret(dir.path()).expect("second load");
        assert_eq!(second.source, SecretSource::IdentityFile);
        assert!(secrets_equal(&first.secret, &second.secret));
    }
}
