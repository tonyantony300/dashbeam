//! Native filesystem blob store creation.

use anyhow::Context;
use data_encoding::HEXLOWER;
use iroh_blobs::store::fs::{options::Options, FsStore};
use rand::RngExt;
use std::path::{Path, PathBuf};

/// Root for every blob store this crate creates. Set once by the shell
/// (Android points it at the app cache dir, where `std::env::temp_dir()` is
/// not writable before Android 13). Left unset, [`temp_dir`] falls back to
/// `std::env::temp_dir()`, so tests and non-Tauri consumers keep working.
pub static TEMP_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// Directory name prefix of every send-side blob store.
pub const SEND_DIR_PREFIX: &str = ".dashbeam-send-";
/// Directory name prefix of every partial-receive blob store.
pub const RECV_DIR_PREFIX: &str = ".dashbeam-recv-";
/// Prefix of a directory holding one staged text item (see `text_item`).
pub const TEXT_DIR_PREFIX: &str = ".dashbeam-text-";
/// Prefixes older builds used. Never created any more; the shell still sweeps
/// them at launch so an upgrade leaves nothing behind in the temp dir.
pub const LEGACY_DIR_PREFIXES: [&str; 2] = [".sendme-send-", ".sendme-recv-"];

pub fn new_send_blobs_dir() -> PathBuf {
    let suffix = rand::rng().random::<[u8; 16]>();
    temp_dir().join(format!("{SEND_DIR_PREFIX}{}", HEXLOWER.encode(&suffix)))
}

pub async fn create_send_store(dir: &Path) -> anyhow::Result<FsStore> {
    let mut options = Options::new(dir);
    // Shared files are referenced where they are (`ImportMode::TryReference`).
    // By default a file up to 16 KiB is instead copied into the store's
    // database, which rewrites several times its size on disk and keeps it in
    // memory: for many small files, the share would mostly write.
    options.inline.max_data_inlined = 0;
    // The store is temporary and deleted with the share, so durability buys
    // nothing: commit the import's entries on the time limit alone instead of
    // every 1000 files, which rewrote the database dozens of times.
    options.batch.max_write_batch = usize::MAX;
    open_store(dir, options)
        .await
        .with_context(|| format!("failed to load send store at {}", dir.display()))
}

/// Whether partial receives are staged inside the destination folder, so the
/// bytes never touch the system temp drive and the export is a rename. Android
/// receives into app-private staging and exports that whole tree afterwards, so
/// a store placed there would be exported along with the files.
pub fn stages_in_destination() -> bool {
    !cfg!(target_os = "android")
}

/// The partial-receive store for `hash_hex` under the temp dir: the only
/// location on Android, the fallback everywhere else.
pub fn temp_recv_store_dir(hash_hex: &str) -> PathBuf {
    temp_dir().join(format!("{RECV_DIR_PREFIX}{hash_hex}"))
}

/// Where a receive of `hash_hex` bound for `output_dir` is staged.
pub fn recv_store_dir(hash_hex: &str, output_dir: &Path) -> PathBuf {
    if stages_in_destination() {
        output_dir.join(format!("{RECV_DIR_PREFIX}{hash_hex}"))
    } else {
        temp_recv_store_dir(hash_hex)
    }
}

/// Prepares the directory a receive stages its files in and returns it.
/// Prefers the destination folder and falls back to the temp dir when the
/// destination cannot be written to, or when an earlier attempt that fell
/// back left its files in the temp dir: they are resumed from there rather
/// than fetched again.
pub async fn create_recv_store(hash_hex: &str, output_dir: &Path) -> anyhow::Result<PathBuf> {
    let fallback = temp_recv_store_dir(hash_hex);
    let staged = recv_store_dir(hash_hex, output_dir);
    if staged != fallback {
        if resumable_in_temp(&staged, &fallback).await {
            match prepare_staging(&fallback).await {
                Ok(()) => {
                    // Remove any empty destination staging dir left by an
                    // earlier attempt that fell back to destination without
                    // staging anything.
                    let _ = tokio::fs::remove_dir(&staged).await;
                    return Ok(fallback);
                }
                Err(temp_err) => {
                    tracing::warn!(
                        "cannot resume staged receive in {}, trying destination: {temp_err:#}",
                        fallback.display()
                    );
                    match prepare_staging(&staged).await {
                        Ok(()) => {
                            hide_dir(&staged);
                            return Ok(staged);
                        }
                        Err(dest_err) => {
                            let _ = tokio::fs::remove_dir_all(&staged).await;
                            return Err(dest_err).with_context(|| {
                                format!(
                                    "failed to prepare recv store at {} (and temp store at {} failed: {temp_err:#})",
                                    staged.display(),
                                    fallback.display()
                                )
                            });
                        }
                    }
                }
            }
        }
        match prepare_staging(&staged).await {
            Ok(()) => {
                hide_dir(&staged);
                return Ok(staged);
            }
            Err(e) => {
                tracing::warn!(
                    "cannot stage receive in {}, using the temp dir: {e:#}",
                    staged.display()
                );
                // Unusable, and nothing will resume from it: a leftover here
                // would be orphaned once the temp-dir receive succeeds.
                let _ = tokio::fs::remove_dir_all(&staged).await;
            }
        }
    }
    prepare_staging(&fallback)
        .await
        .with_context(|| format!("failed to prepare recv store at {}", fallback.display()))?;
    Ok(fallback)
}

/// Whether only the temp dir holds an earlier attempt's staging for this
/// receive. A legacy store there is not one: nothing resumes from it. An empty
/// destination staging dir holds nothing to resume from and does not block
/// reusing the temp store.
async fn resumable_in_temp(staged: &Path, fallback: &Path) -> bool {
    let exists = |path: &Path| tokio::fs::try_exists(path.to_path_buf());
    !has_staged_entries(staged).await
        && exists(fallback).await.unwrap_or(false)
        && !exists(&fallback.join(LEGACY_STORE_DB))
            .await
            .unwrap_or(true)
}

async fn has_staged_entries(dir: &Path) -> bool {
    match tokio::fs::read_dir(dir).await {
        Ok(mut entries) => entries.next_entry().await.map_or(true, |e| e.is_some()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => true,
    }
}

/// Builds before staged files kept a partial receive in an iroh-blobs store
/// (`blobs.db` beside `data/`) under the same name. Nothing reads that layout
/// any more, so such a leftover is deleted rather than resumed from: its
/// files are fetched again, and none of it lingers once the receive succeeds.
const LEGACY_STORE_DB: &str = "blobs.db";

async fn prepare_staging(dir: &Path) -> anyhow::Result<()> {
    if tokio::fs::try_exists(dir.join(LEGACY_STORE_DB))
        .await
        .unwrap_or(false)
    {
        tracing::info!(
            "clearing a blob store left by an older build at {}",
            dir.display()
        );
        tokio::fs::remove_dir_all(dir)
            .await
            .with_context(|| format!("cannot clear the old store at {}", dir.display()))?;
    }
    probe_dir(dir, false).await
}

/// How long a store may take to open before it is treated as failed.
const STORE_OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// Opens a blob store in `dir`, never hanging.
///
/// What the store needs (a writable directory and file locking) is probed with
/// plain file operations first, so an unusable folder fails fast with a clear
/// reason. The open itself is bounded as a backstop: iroh-blobs before 0.104
/// deadlocked instead of returning an error when its setup failed.
async fn open_store(dir: &Path, options: Options) -> anyhow::Result<FsStore> {
    probe_dir(dir, true).await?;
    let load = FsStore::load_with_opts(dir.join("blobs.db"), options);
    match tokio::time::timeout(STORE_OPEN_TIMEOUT, load).await {
        Ok(store) => Ok(store?),
        Err(_) => anyhow::bail!("timed out opening the blob store"),
    }
}

/// Creates `dir` and checks that files can be created in it and, when
/// `needs_lock` (a blob store's database), locked.
async fn probe_dir(dir: &Path, needs_lock: bool) -> anyhow::Result<()> {
    let dir = dir.to_path_buf();
    tokio::task::spawn_blocking(move || probe_dir_blocking(&dir, needs_lock))
        .await
        .context("store probe panicked")?
}

fn probe_dir_blocking(dir: &Path, needs_lock: bool) -> anyhow::Result<()> {
    std::fs::create_dir_all(dir).context("cannot create the store dir")?;
    let probe = dir.join(".probe");
    let result = (|| {
        let file = std::fs::File::create(&probe).context("store dir is not writable")?;
        // std has no `try_lock` on Android (always `Unsupported`), and redb
        // opens unlocked there anyway; the store only ever lives in app cache.
        #[cfg(not(target_os = "android"))]
        if needs_lock {
            file.try_lock()
                .map_err(|e| anyhow::anyhow!("file locking unavailable: {e}"))?;
            file.unlock().context("file locking unavailable")?;
        }
        #[cfg(target_os = "android")]
        let _ = needs_lock;
        drop(file);
        anyhow::Ok(())
    })();
    let _ = std::fs::remove_file(&probe);
    result
}

/// Dot-prefixed names are not hidden on Windows; set the attribute so the
/// staging folder stays out of the user's way in Explorer.
#[cfg(windows)]
fn hide_dir(path: &Path) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN};

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that outlives the call.
    if unsafe { SetFileAttributesW(wide.as_ptr(), FILE_ATTRIBUTE_HIDDEN) } == 0 {
        tracing::debug!("could not hide {}", path.display());
    }
}

#[cfg(not(windows))]
fn hide_dir(_path: &Path) {}

pub fn temp_dir() -> PathBuf {
    TEMP_DIR.get().cloned().unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "android"))]
    #[tokio::test]
    async fn a_store_left_by_an_older_build_is_cleared_before_staging() {
        let output = tempfile::TempDir::new().expect("tempdir");
        let hash = random_hash();
        let legacy = recv_store_dir(&hash, output.path());
        std::fs::create_dir_all(legacy.join("data")).expect("mkdir");
        std::fs::write(legacy.join(LEGACY_STORE_DB), b"db").expect("write");

        let staging = create_recv_store(&hash, output.path())
            .await
            .expect("staging");

        assert_eq!(staging, legacy);
        assert!(std::fs::read_dir(&staging).expect("read").next().is_none());
    }

    #[cfg(not(target_os = "android"))]
    #[tokio::test]
    async fn staging_an_earlier_attempt_left_in_temp_is_resumed_there() {
        let output = tempfile::TempDir::new().expect("tempdir");
        let hash = random_hash();
        let in_temp = temp_recv_store_dir(&hash);
        std::fs::create_dir_all(&in_temp).expect("mkdir");

        let staging = create_recv_store(&hash, output.path()).await;
        let _ = std::fs::remove_dir_all(&in_temp);

        assert_eq!(staging.expect("staging"), in_temp);
        assert!(!recv_store_dir(&hash, output.path()).exists());
    }

    #[cfg(not(target_os = "android"))]
    #[tokio::test]
    async fn unwritable_temp_store_falls_back_to_destination() {
        let output = tempfile::TempDir::new().expect("tempdir");
        let hash = random_hash();
        let in_temp = temp_recv_store_dir(&hash);
        // Block the write probe in temp so preparing it fails while destination is writable.
        std::fs::create_dir_all(in_temp.join(".probe")).expect("mkdir");

        let staging = create_recv_store(&hash, output.path()).await;
        let _ = std::fs::remove_dir_all(&in_temp);

        assert_eq!(
            staging.expect("destination fallback"),
            recv_store_dir(&hash, output.path())
        );
    }

    #[cfg(not(target_os = "android"))]
    #[tokio::test]
    async fn empty_destination_store_does_not_hide_resumable_temp_store() {
        let output = tempfile::TempDir::new().expect("tempdir");
        let hash = random_hash();
        let in_temp = temp_recv_store_dir(&hash);
        let in_dest = recv_store_dir(&hash, output.path());
        std::fs::create_dir_all(&in_temp).expect("mkdir temp");
        std::fs::write(in_temp.join("staged"), b"data").expect("write temp");
        std::fs::create_dir_all(&in_dest).expect("mkdir empty dest");

        let staging = create_recv_store(&hash, output.path()).await;
        let _ = std::fs::remove_dir_all(&in_temp);

        assert_eq!(staging.expect("staging"), in_temp);
        assert!(
            !in_dest.exists(),
            "empty destination dir should be removed when temp store is reused"
        );
    }

    #[cfg(not(target_os = "android"))]
    #[tokio::test]
    async fn nonempty_destination_store_takes_precedence_over_temp_store() {
        let output = tempfile::TempDir::new().expect("tempdir");
        let hash = random_hash();
        let in_temp = temp_recv_store_dir(&hash);
        let in_dest = recv_store_dir(&hash, output.path());
        std::fs::create_dir_all(&in_temp).expect("mkdir temp");
        std::fs::write(in_temp.join("staged"), b"temp").expect("write temp");
        std::fs::create_dir_all(&in_dest).expect("mkdir dest");
        std::fs::write(in_dest.join("staged"), b"dest").expect("write dest");

        let staging = create_recv_store(&hash, output.path()).await;
        let _ = std::fs::remove_dir_all(&in_temp);

        assert_eq!(staging.expect("staging"), in_dest);
        assert!(in_dest.join("staged").exists());
    }

    fn random_hash() -> String {
        HEXLOWER.encode(&rand::rng().random::<[u8; 32]>())
    }

    /// Regression: this used to hang forever inside iroh-blobs.
    #[tokio::test(flavor = "multi_thread")]
    async fn opening_a_store_where_a_file_sits_fails_instead_of_hanging() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let blocked = dir.path().join("store");
        std::fs::write(&blocked, b"not a directory").expect("write");

        let open = open_store(&blocked, Options::new(&blocked));
        let opened = tokio::time::timeout(std::time::Duration::from_secs(10), open)
            .await
            .expect("open_store must return, not hang");

        assert!(opened.is_err());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_store_opens_in_a_usable_directory() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let store_dir = dir.path().join("store");

        let store = open_store(&store_dir, Options::new(&store_dir))
            .await
            .expect("open");

        assert!(!store_dir.join(".probe").exists(), "the probe cleans up");
        store.shutdown().await.expect("shutdown");
    }
}
