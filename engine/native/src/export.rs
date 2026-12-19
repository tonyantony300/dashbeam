//! Native filesystem export: staged files → their names under the destination.
//!
//! Skipping `fsync` on placed files (and their parent directories) is
//! deliberate: per-file fsync latency is what made many-file receives slow.

use anyhow::Context;
use iroh_blobs::{format::collection::Collection, Hash};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::download::{hash_file_into, staged_path, HASH_BUFFER};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportConflict {
    pub original: String,
    pub resolved: String,
}

/// One entry an earlier attempt placed.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PlacedEntry {
    pub size: u64,
    pub hash: Hash,
    /// Path relative to `output_dir` (always valid UTF-8, using `/`
    /// separators), so non-UTF-8 output directories serialize losslessly and
    /// recovery can re-check that the file is still present on disk.
    pub relative_target: String,
    /// The name it was saved under when its own was taken, so the attempt
    /// that completes the receive still reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conflict: Option<ExportConflict>,
}

/// Collection entries an earlier attempt already placed in this output
/// directory, by index. Their staged files may be gone; a retry neither needs
/// them nor places those entries again.
pub type Placed = HashMap<usize, PlacedEntry>;

/// One line of the placement journal.
#[derive(serde::Serialize, serde::Deserialize)]
struct JournalLine {
    index: usize,
    #[serde(flatten)]
    entry: PlacedEntry,
}

/// Normalizes `path` so equivalent spellings of the same destination folder
/// (such as trailing slashes, `.` components, or symlinks) map to the same
/// placement journal.
fn normalize_dir(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.components().collect())
}

/// The journal in `staging` that placement into `output_dir` appends one JSON
/// line to per placed entry. The temp-dir staging is keyed by the collection
/// alone, so a retry into another folder must not take the entries placed in
/// this one as done: the name carries the normalized folder's hash. `placed-`
/// keeps it apart from the staged files, which are named by bare hashes.
fn journal_path(staging: &Path, output_dir: &Path) -> PathBuf {
    let normalized = normalize_dir(output_dir);
    let dir = Hash::new(normalized.as_os_str().as_encoded_bytes());
    staging.join(format!("placed-{}", dir.to_hex()))
}

fn placed_file_intact(
    output_dir: &Path,
    entry: &PlacedEntry,
    hash_buf: &mut Vec<u8>,
    stop: &AtomicBool,
) -> bool {
    if stop.load(Ordering::Relaxed) {
        return false;
    }
    let Ok(target) = get_export_path(output_dir, &entry.relative_target) else {
        return false;
    };
    if !std::fs::metadata(&target).is_ok_and(|meta| meta.is_file() && meta.len() == entry.size) {
        return false;
    }
    if hash_buf.is_empty() {
        hash_buf.resize(HASH_BUFFER, 0);
    }
    hash_file_into(&target, hash_buf, stop).is_ok_and(|hash| hash == entry.hash)
}

/// The entries recorded as placed into `output_dir` whose output files are
/// actually present with the expected size and hash; empty when none are. A
/// torn last line is ignored, and an entry whose output never reached storage
/// or changed on disk is dropped so the retry places or refetches it.
pub async fn load_placed(staging: &Path, output_dir: &Path, stop: Arc<AtomicBool>) -> Placed {
    let staging = staging.to_path_buf();
    let output_dir = output_dir.to_path_buf();
    tokio::task::spawn_blocking(move || load_placed_blocking(&staging, &output_dir, &stop))
        .await
        .unwrap_or_default()
}

fn load_placed_blocking(staging: &Path, output_dir: &Path, stop: &AtomicBool) -> Placed {
    let Ok(journal) = std::fs::read(journal_path(staging, output_dir)) else {
        return Placed::new();
    };
    let mut hash_buf = Vec::new();
    let mut placed = Placed::new();
    for raw in journal.split(|&b| b == b'\n') {
        if stop.load(Ordering::Relaxed) {
            return Placed::new();
        }
        let Ok(line) = serde_json::from_slice::<JournalLine>(raw) else {
            continue;
        };
        if placed_file_intact(output_dir, &line.entry, &mut hash_buf, stop) {
            placed.insert(line.index, line.entry);
        }
    }
    placed
}

/// Confirms every entry from `placed` is still present in `output_dir` with
/// the expected hash before the receive reports success and deletes `staging`.
/// If an earlier output was removed or modified while a retry was running,
/// returning an error keeps staging so the next attempt drops it from `placed`
/// and refetches it.
pub async fn verify_placed(
    output_dir: &Path,
    placed: &Placed,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<()> {
    if placed.is_empty() {
        return Ok(());
    }
    let output_dir = output_dir.to_path_buf();
    let entries: Vec<PlacedEntry> = placed.values().cloned().collect();
    tokio::task::spawn_blocking(move || {
        let mut hash_buf = Vec::new();
        for entry in &entries {
            anyhow::ensure!(!stop.load(Ordering::Relaxed), "cancelled");
            if !placed_file_intact(&output_dir, entry, &mut hash_buf, &stop) {
                anyhow::ensure!(!stop.load(Ordering::Relaxed), "cancelled");
                anyhow::bail!(
                    "previously placed file {} is missing or changed; retry the transfer",
                    entry.relative_target
                );
            }
        }
        Ok(())
    })
    .await
    .context("placed-file verification panicked")?
}

/// Moves the files staged in `staging` into `output_dir` under their
/// collection names, resolving filename conflicts when needed. Entries in
/// `placed` are left alone; each one placed now is recorded beside them.
///
/// A staged file is renamed into place, so the payload never exists twice;
/// across volumes (the temp-dir fallback) it is copied. A blob listed under
/// several names is copied from the staged file for each but the last name,
/// which gets the staged file itself.
///
/// The conflicts returned include those of the entries in `placed`.
///
/// Setting `stop` ends placement before the next file; the files not yet
/// placed stay staged. The future may be dropped, but the placement it
/// started runs on until it stops, so await it after setting `stop`.
pub async fn move_into_place(
    staging: &Path,
    collection: &Collection,
    output_dir: &Path,
    placed: &Placed,
    keep_staged: bool,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<Vec<ExportConflict>> {
    let staging = staging.to_path_buf();
    let output_dir = output_dir.to_path_buf();
    let mut earlier = Vec::new();
    let mut entries: Vec<(usize, String, Hash)> = Vec::new();
    for (index, (name, hash)) in collection.iter().enumerate() {
        match placed.get(&index).filter(|entry| entry.hash == *hash) {
            Some(entry) => earlier.extend(entry.conflict.clone()),
            None => entries.push((index, name.clone(), *hash)),
        }
    }
    let mut conflicts = tokio::task::spawn_blocking(move || {
        place_all(&staging, &entries, &output_dir, keep_staged, &stop)
    })
    .await
    .context("export panicked")??;
    if !earlier.is_empty() {
        earlier.append(&mut conflicts);
        conflicts = earlier;
    }
    Ok(conflicts)
}

/// Opens the placement journal for appending. If the final line has no
/// trailing newline, keeps it (adding `\n`) when it is a complete JSON record
/// and truncates it otherwise so subsequent records are never glued onto a
/// torn write.
fn open_journal(path: &Path) -> std::io::Result<std::fs::File> {
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    let len = file.metadata()?.len();
    if len > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0u8; 1];
        file.read_exact(&mut last)?;
        if last[0] != b'\n' {
            file.seek(SeekFrom::Start(0))?;
            let mut contents = Vec::with_capacity(len as usize);
            file.read_to_end(&mut contents)?;
            let valid_len = contents
                .iter()
                .rposition(|&b| b == b'\n')
                .map_or(0, |pos| pos + 1) as u64;
            if serde_json::from_slice::<JournalLine>(&contents[valid_len as usize..]).is_ok() {
                file.seek(SeekFrom::End(0))?;
                file.write_all(b"\n")?;
                return Ok(file);
            }
            file.set_len(valid_len)?;
            file.seek(SeekFrom::Start(valid_len))?;
        }
    }
    Ok(file)
}

fn place_all(
    staging: &Path,
    entries: &[(usize, String, Hash)],
    output_dir: &Path,
    keep_staged: bool,
    stop: &AtomicBool,
) -> anyhow::Result<Vec<ExportConflict>> {
    // Create the destination before deriving the journal key so `normalize_dir`
    // canonicalizes it consistently on this attempt and any retry.
    std::fs::create_dir_all(output_dir).map_err(|e| {
        anyhow::anyhow!("failed creating export dir {}: {}", output_dir.display(), e)
    })?;
    let journal_path = journal_path(staging, output_dir);
    let mut journal = open_journal(&journal_path)
        .with_context(|| format!("cannot open {}", journal_path.display()))?;
    let mut conflicts = Vec::new();
    let mut remaining: HashMap<Hash, usize> = HashMap::new();
    for (_, _, hash) in entries {
        *remaining.entry(*hash).or_default() += 1;
    }
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    created_dirs.insert(output_dir.to_path_buf());
    let mut line_buf: Vec<u8> = Vec::with_capacity(256);
    let mut parent_same_volume: HashMap<PathBuf, bool> = HashMap::new();

    for (index, name, hash) in entries {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), "placement stopped");
        let desired_target = get_export_path(output_dir, name)?;
        let (target, relative_target, conflict) = if desired_target.exists() {
            let (resolved, resolved_name) = resolve_conflict_path(&desired_target)?;
            let relative = match name.rsplit_once('/') {
                Some((dir, _)) => format!("{dir}/{resolved_name}"),
                None => resolved_name,
            };
            let conflict = ExportConflict {
                original: desired_target.to_string_lossy().to_string(),
                resolved: resolved.to_string_lossy().to_string(),
            };
            (resolved, relative, Some(conflict))
        } else {
            (desired_target, name.clone(), None)
        };

        if let Some(parent) = target.parent() {
            if !created_dirs.contains(parent) {
                std::fs::create_dir_all(parent).map_err(|e| {
                    anyhow::anyhow!("failed creating export parent {}: {}", parent.display(), e)
                })?;
                created_dirs.insert(parent.to_path_buf());
            }
        }

        // Copies come from the verified staged file, never from an earlier
        // output the user may already be changing. When `keep_staged` is set
        // (temp-dir fallback or Android, where each retry gets a new output
        // root), staged files stay intact until the whole receive completes.
        let copies_left = remaining.entry(*hash).or_default();
        *copies_left -= 1;
        let move_source = !keep_staged && *copies_left == 0;
        let source = staged_path(staging, hash);
        let size = std::fs::metadata(&source)
            .map_err(|cause| anyhow::anyhow!("error exporting {}: {}", name, cause))?
            .len();

        // Record placement intent before publishing so a process exit right
        // after renaming `source` into `target` still recovers on retry (verified
        // against `size` and `hash`); if publication did not happen, the staged
        // copy remains and retry ignores the unfulfilled record.
        let line = JournalLine {
            index: *index,
            entry: PlacedEntry {
                size,
                hash: *hash,
                relative_target,
                conflict,
            },
        };
        line_buf.clear();
        serde_json::to_writer(&mut line_buf, &line)?;
        line_buf.push(b'\n');

        let journal_pos = journal
            .stream_position()
            .with_context(|| format!("could not seek journal for {name}"))?;
        journal
            .write_all(&line_buf)
            .with_context(|| format!("could not record {name} as placed"))?;

        let parent = target.parent().unwrap_or(output_dir);
        let same_vol = parent_same_volume
            .entry(parent.to_path_buf())
            .or_insert_with(|| same_volume(staging, parent));

        if let Err(cause) = place_file(staging, &source, &target, move_source, same_vol) {
            let _ = journal.set_len(journal_pos);
            let _ = journal.seek(SeekFrom::Start(journal_pos));
            return Err(anyhow::anyhow!("error exporting {}: {}", name, cause));
        }
        conflicts.extend(line.entry.conflict);
    }

    Ok(conflicts)
}

/// Puts the staged `source` at `target`: renamed when `move_source` is true
/// and the volume allows, otherwise published without removing `source`.
/// Returns whether `source` is still in `staging`.
fn place_file(
    staging: &Path,
    source: &Path,
    target: &Path,
    move_source: bool,
    same_volume: &mut bool,
) -> std::io::Result<bool> {
    if move_source && *same_volume {
        match std::fs::rename(source, target) {
            Ok(()) => return Ok(false),
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                *same_volume = false;
            }
            // Most likely another volume; a copy surfaces any other cause.
            Err(_) => {}
        }
    }
    // Android exports into a private per-attempt staging tree that nothing
    // else edits, so hard-linking avoids duplicating the payload on disk while
    // keeping `source` intact for offline retries.
    #[cfg(target_os = "android")]
    if !move_source && *same_volume && std::fs::hard_link(source, target).is_ok() {
        return Ok(true);
    }
    // When staging lives on the same volume as `target`, copy inside `staging`
    // and rename into place: atomic, and if the process dies mid-copy the temp
    // file stays inside the staging dir where the launch sweep cleans it up.
    if !move_source && *same_volume {
        match copy_via_staging(staging, source, target) {
            Ok(()) => return Ok(true),
            Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
                *same_volume = false;
            }
            Err(_) => {}
        }
    }
    copy_to_target(source, target)?;
    Ok(true)
}

fn existing_ancestor(mut path: &Path) -> Option<&Path> {
    loop {
        if path.exists() {
            return Some(path);
        }
        path = path.parent()?;
    }
}

/// Whether `a` and `b` live on the same volume, so cross-volume placement
/// skips `copy_via_staging` instead of copying every file twice (into staging,
/// failing the rename, then copying again to `target`).
#[cfg(unix)]
fn same_volume(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Some(a), Some(b)) = (existing_ancestor(a), existing_ancestor(b)) else {
        return false;
    };
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(ma), Ok(mb)) => ma.dev() == mb.dev(),
        _ => false,
    }
}

#[cfg(windows)]
fn same_volume(a: &Path, b: &Path) -> bool {
    let (Some(a), Some(b)) = (existing_ancestor(a), existing_ancestor(b)) else {
        return false;
    };
    match (volume_id(a), volume_id(b)) {
        (Some(va), Some(vb)) => va == vb,
        _ => false,
    }
}

#[cfg(windows)]
fn volume_id(path: &Path) -> Option<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    };

    let resolved = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let wide: Vec<u16> = resolved.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut mount = vec![0u16; wide.len().max(260)];
    // SAFETY: `wide` is NUL-terminated UTF-16 and `mount` has `mount.len()` u16 elements.
    if unsafe { GetVolumePathNameW(wide.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) } == 0 {
        return None;
    }
    let mount_len = mount.iter().position(|&c| c == 0)?;
    mount.truncate(mount_len + 1);

    // Resolve to a unique volume GUID path when possible (matching distinct
    // mount points of the same volume); fall back to the mount path itself
    // (e.g. UNC shares).
    let mut guid = [0u16; 64];
    // SAFETY: `mount` is NUL-terminated UTF-16 and `guid` has `guid.len()` u16 elements.
    if unsafe {
        GetVolumeNameForVolumeMountPointW(mount.as_ptr(), guid.as_mut_ptr(), guid.len() as u32)
    } != 0
    {
        if let Some(guid_len) = guid.iter().position(|&c| c == 0) {
            return Some(guid[..guid_len].to_vec());
        }
    }
    mount.pop();
    for c in &mut mount {
        if (b'A' as u16..=b'Z' as u16).contains(c) {
            *c += 32;
        }
    }
    Some(mount)
}

#[cfg(not(any(unix, windows)))]
fn same_volume(_a: &Path, _b: &Path) -> bool {
    false
}

fn copy_via_staging(staging: &Path, source: &Path, target: &Path) -> std::io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = staging.join(format!(".copy-{}", SEQ.fetch_add(1, Ordering::Relaxed)));
    let result = (|| -> std::io::Result<()> {
        std::fs::copy(source, &tmp)?;
        std::fs::rename(&tmp, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Cross-volume fallback: writes directly to `target` with `create_new` so it
/// never clobbers an existing file, follows a symlink, or leaves hidden temp
/// files behind in the user's folder if the process dies mid-copy.
fn copy_to_target(source: &Path, target: &Path) -> std::io::Result<()> {
    let mut dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let result = (|| -> std::io::Result<()> {
        let mut src = std::fs::File::open(source)?;
        std::io::copy(&mut src, &mut dst)?;
        drop(dst);
        std::fs::set_permissions(target, std::fs::metadata(source)?.permissions())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(target);
    }
    result
}

fn resolve_conflict_path(path: &Path) -> anyhow::Result<(PathBuf, String)> {
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("path has no parent: {}", path.display()))?;

    let file_name = path
        .file_name()
        .and_then(|x| x.to_str())
        .ok_or_else(|| anyhow::anyhow!("invalid filename: {}", path.display()))?;

    let stem = path
        .file_stem()
        .and_then(|x| x.to_str())
        .ok_or_else(|| anyhow::anyhow!("invalid file stem: {}", path.display()))?;

    let extension = path.extension().and_then(|x| x.to_str());

    for index in 1..10_000u32 {
        let candidate_name = if let Some(ext) = extension {
            format!("{} ({}).{}", stem, index, ext)
        } else {
            format!("{} ({})", file_name, index)
        };
        let candidate = parent.join(&candidate_name);
        if !candidate.exists() {
            return Ok((candidate, candidate_name));
        }
    }

    anyhow::bail!("too many filename conflicts for {}", path.display())
}

fn get_export_path(root: &Path, name: &str) -> anyhow::Result<PathBuf> {
    let parts = name.split('/');
    let mut path = root.to_path_buf();
    for part in parts {
        validate_path_component(part)?;
        path.push(part);
    }
    Ok(path)
}

fn validate_path_component(component: &str) -> anyhow::Result<()> {
    anyhow::ensure!(!component.is_empty(), "empty path component");
    anyhow::ensure!(!component.contains('/'), "contains /");
    anyhow::ensure!(!component.contains('\\'), "contains \\");
    anyhow::ensure!(!component.contains(':'), "contains colon");
    anyhow::ensure!(component != "..", "parent directory traversal");
    anyhow::ensure!(component != ".", "current directory reference");
    anyhow::ensure!(!component.contains('\0'), "contains null byte");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stages `data` in `staging` and returns the collection entry for it.
    fn staged_entry(
        staging: &Path,
        index: usize,
        name: &str,
        data: &[u8],
    ) -> (usize, String, Hash) {
        let hash = Hash::new(data);
        std::fs::write(staged_path(staging, &hash), data).unwrap();
        (index, name.to_string(), hash)
    }

    fn no_stop() -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(false))
    }

    #[tokio::test]
    async fn placements_count_only_for_the_folder_they_went_to() {
        let (staging, a, b) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let entry = staged_entry(staging.path(), 0, "a.bin", b"payload");

        place_all(
            staging.path(),
            &[entry],
            a.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        assert_eq!(
            load_placed(staging.path(), a.path(), no_stop()).await.len(),
            1
        );
        assert!(load_placed(staging.path(), b.path(), no_stop())
            .await
            .is_empty());
    }

    #[tokio::test]
    async fn a_resolved_name_is_kept_for_the_attempt_that_finishes() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(out.path().join("a.bin"), b"theirs").unwrap();
        let entry = staged_entry(staging.path(), 0, "a.bin", b"payload");
        place_all(
            staging.path(),
            &[entry],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();
        let placed = load_placed(staging.path(), out.path(), no_stop()).await;
        let collection: Collection = [("a.bin", Hash::new(b"payload"))].into_iter().collect();

        let conflicts = move_into_place(
            staging.path(),
            &collection,
            out.path(),
            &placed,
            false,
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .unwrap();

        let resolved: Vec<&str> = conflicts.iter().map(|c| c.resolved.as_str()).collect();
        let expected = out.path().join("a (1).bin");
        assert_eq!(resolved, [expected.to_str().unwrap()]);
    }

    #[tokio::test]
    async fn equivalent_output_paths_share_one_journal() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let entry = staged_entry(staging.path(), 0, "a.bin", b"payload");
        place_all(
            staging.path(),
            &[entry],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let with_dot = out.path().join(".");
        let with_slash = PathBuf::from(format!("{}/", out.path().display()));
        assert_eq!(
            load_placed(staging.path(), &with_dot, no_stop())
                .await
                .len(),
            1
        );
        assert_eq!(
            load_placed(staging.path(), &with_slash, no_stop())
                .await
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn torn_journal_tail_is_repaired_before_appending() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let first = staged_entry(staging.path(), 0, "a.bin", b"aaa");
        place_all(
            staging.path(),
            &[first],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        // Simulate an interrupted write leaving a half-written JSON line without '\n'.
        let jp = journal_path(staging.path(), out.path());
        let mut f = std::fs::OpenOptions::new().append(true).open(&jp).unwrap();
        f.write_all(br#"{"index":99,"relative_target":"x""#)
            .unwrap();
        drop(f);

        let second = staged_entry(staging.path(), 1, "b.bin", b"bbbb");
        place_all(
            staging.path(),
            &[second],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let placed = load_placed(staging.path(), out.path(), no_stop()).await;
        assert_eq!(placed.len(), 2);
        assert_eq!(placed[&0].size, 3);
        assert_eq!(placed[&1].size, 4);
    }

    #[tokio::test]
    async fn complete_journal_tail_without_newline_is_preserved() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let first = staged_entry(staging.path(), 0, "a.bin", b"aaa");
        place_all(
            staging.path(),
            &[first],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        // Strip only the trailing newline from the valid journal record.
        let jp = journal_path(staging.path(), out.path());
        let raw = std::fs::read(&jp).unwrap();
        assert_eq!(raw.last(), Some(&b'\n'));
        std::fs::write(&jp, &raw[..raw.len() - 1]).unwrap();

        let second = staged_entry(staging.path(), 1, "b.bin", b"bbbb");
        place_all(
            staging.path(),
            &[second],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let placed = load_placed(staging.path(), out.path(), no_stop()).await;
        assert_eq!(placed.len(), 2);
        assert_eq!(placed[&0].size, 3);
        assert_eq!(placed[&1].size, 4);
    }

    #[tokio::test]
    async fn torn_multibyte_utf8_tail_does_not_hide_earlier_journal_entries() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let first = staged_entry(staging.path(), 0, "a.bin", b"aaa");
        place_all(
            staging.path(),
            &[first],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        // Append a torn second record cut right through the multi-byte UTF-8
        // sequence for 'é' (0xC3 0xA9), making the file invalid UTF-8 overall.
        let jp = journal_path(staging.path(), out.path());
        let mut f = std::fs::OpenOptions::new().append(true).open(&jp).unwrap();
        f.write_all(b"{\"index\":1,\"size\":4,\"relative_target\":\"caf\xc3")
            .unwrap();
        drop(f);

        let placed = load_placed(staging.path(), out.path(), no_stop()).await;
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[&0].size, 3);
        assert_eq!(placed[&0].relative_target, "a.bin");
    }

    #[test]
    fn same_volume_detects_matching_dirs_and_uncreated_children() {
        let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        assert!(same_volume(a.path(), b.path()));
        assert!(same_volume(a.path(), &b.path().join("not/created/yet")));
    }

    #[test]
    fn place_file_skips_staging_copy_when_not_same_volume() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let (_, _, hash) = staged_entry(staging.path(), 0, "a.bin", b"payload");
        let source = staged_path(staging.path(), &hash);
        let target = out.path().join("a.bin");
        let mut same_vol = false;

        let source_kept = place_file(staging.path(), &source, &target, false, &mut same_vol)
            .expect("place_file");

        assert!(source_kept);
        assert!(!same_vol);
        assert!(source.exists());
        assert_eq!(std::fs::read(&target).unwrap(), b"payload");
    }

    #[tokio::test]
    async fn journal_entry_whose_output_is_missing_is_not_trusted() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let entry = staged_entry(staging.path(), 0, "a.bin", b"payload");
        place_all(
            staging.path(),
            &[entry],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let placed = load_placed(staging.path(), out.path(), no_stop()).await;
        assert!(verify_placed(out.path(), &placed, no_stop()).await.is_ok());

        // Simulate a crash or user deletion where the journal survived but the output did not.
        std::fs::remove_file(out.path().join("a.bin")).unwrap();

        assert!(load_placed(staging.path(), out.path(), no_stop())
            .await
            .is_empty());
        assert!(verify_placed(out.path(), &placed, no_stop()).await.is_err());
    }

    #[tokio::test]
    async fn journal_entry_whose_output_changed_with_same_size_is_not_trusted() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let entry = staged_entry(staging.path(), 0, "a.bin", b"abc");
        place_all(
            staging.path(),
            &[entry],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let placed = load_placed(staging.path(), out.path(), no_stop()).await;
        assert!(verify_placed(out.path(), &placed, no_stop()).await.is_ok());

        // Overwrite with different content of identical length.
        std::fs::write(out.path().join("a.bin"), b"xyz").unwrap();

        assert!(load_placed(staging.path(), out.path(), no_stop())
            .await
            .is_empty());
        assert!(verify_placed(out.path(), &placed, no_stop()).await.is_err());
    }

    #[tokio::test]
    async fn uncreated_destination_keeps_stable_journal_key_after_placement() {
        let (staging, parent) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        // Path through `..` that does not exist yet: before creation
        // `normalize_dir` cannot canonicalize it, after creation it can.
        let uncreated = parent.path().join("sub").join("..").join("incoming");
        let entry = staged_entry(staging.path(), 0, "a.bin", b"payload");
        place_all(
            staging.path(),
            &[entry],
            &uncreated,
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let canonical = parent.path().join("incoming");
        assert_eq!(
            load_placed(staging.path(), &canonical, no_stop())
                .await
                .len(),
            1
        );
        assert_eq!(
            load_placed(staging.path(), &uncreated, no_stop())
                .await
                .len(),
            1
        );
    }

    #[tokio::test]
    async fn verify_placed_stops_when_cancelled() {
        let (staging, out) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let entry = staged_entry(staging.path(), 0, "a.bin", b"payload");
        place_all(
            staging.path(),
            &[entry],
            out.path(),
            false,
            &AtomicBool::new(false),
        )
        .unwrap();
        let placed = load_placed(staging.path(), out.path(), no_stop()).await;

        let err = verify_placed(out.path(), &placed, Arc::new(AtomicBool::new(true)))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("cancelled"));
    }

    // APFS on macOS rejects non-UTF-8 directory names with EILSEQ; Linux allows them.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn non_utf8_output_dir_records_and_reloads_journal() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let base = tempfile::tempdir().unwrap();
        let staging = tempfile::tempdir().unwrap();
        let out = base.path().join(OsStr::from_bytes(b"dir-\xff-recv"));
        std::fs::create_dir_all(&out).unwrap();
        let entry = staged_entry(staging.path(), 0, "nested/a.bin", b"payload");

        place_all(
            staging.path(),
            &[entry],
            &out,
            false,
            &AtomicBool::new(false),
        )
        .unwrap();

        let placed = load_placed(staging.path(), &out, no_stop()).await;
        assert_eq!(placed.len(), 1);
        assert_eq!(placed[&0].relative_target, "nested/a.bin");
        assert!(verify_placed(&out, &placed, no_stop()).await.is_ok());
    }

    #[tokio::test]
    async fn keep_staged_preserves_staged_files_for_retry_to_another_root() {
        let (staging, first_out, retry_out) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        let a = staged_entry(staging.path(), 0, "a.bin", b"alpha");
        let b = staged_entry(staging.path(), 1, "sub/b.bin", b"beta");
        // Block `sub/` in the first output root so placement fails partway.
        std::fs::write(first_out.path().join("sub"), b"blocker").unwrap();

        let err = place_all(
            staging.path(),
            &[a.clone(), b.clone()],
            first_out.path(),
            true,
            &AtomicBool::new(false),
        );
        assert!(err.is_err());
        assert!(staged_path(staging.path(), &a.2).exists());
        assert!(staged_path(staging.path(), &b.2).exists());

        // Retry into a brand-new output root (as Android does) completes offline.
        place_all(
            staging.path(),
            &[a, b],
            retry_out.path(),
            true,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(
            std::fs::read(retry_out.path().join("a.bin")).unwrap(),
            b"alpha"
        );
        assert_eq!(
            std::fs::read(retry_out.path().join("sub/b.bin")).unwrap(),
            b"beta"
        );
    }

    #[test]
    fn validate_rejects_empty() {
        assert!(validate_path_component("").is_err());
    }

    #[test]
    fn validate_rejects_slash() {
        assert!(validate_path_component("a/b").is_err());
    }

    #[test]
    fn validate_rejects_backslash() {
        assert!(validate_path_component("a\\b").is_err());
    }

    #[test]
    fn validate_rejects_parent_traversal() {
        assert!(validate_path_component("..").is_err());
    }

    #[test]
    fn validate_rejects_dot() {
        assert!(validate_path_component(".").is_err());
    }

    #[test]
    fn validate_rejects_null_byte() {
        assert!(validate_path_component("a\0b").is_err());
    }

    #[test]
    fn validate_rejects_colon() {
        assert!(validate_path_component("C:foo").is_err());
    }

    #[test]
    fn validate_accepts_normal() {
        assert!(validate_path_component("file.txt").is_ok());
        assert!(validate_path_component("my-file_v2.tar.gz").is_ok());
    }

    #[test]
    fn get_export_path_blocks_drive_prefix() {
        let root = Path::new("/tmp/test");
        assert!(get_export_path(root, "C:foo").is_err());
    }

    #[test]
    fn get_export_path_blocks_traversal() {
        let root = Path::new("/tmp/test");
        assert!(get_export_path(root, "../etc/passwd").is_err());
        assert!(get_export_path(root, "subdir/../../etc/passwd").is_err());
    }

    #[test]
    fn get_export_path_blocks_backslash() {
        assert!(get_export_path(Path::new("/tmp/test"), "file\\name").is_err());
    }

    #[test]
    fn get_export_path_allows_normal() {
        let p = get_export_path(Path::new("/tmp/test"), "subdir/file.txt").unwrap();
        assert_eq!(p, PathBuf::from("/tmp/test/subdir/file.txt"));
    }
}
