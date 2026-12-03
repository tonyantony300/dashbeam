//! Native filesystem export: staged files → their names under the destination.

use anyhow::Context;
use iroh_blobs::{format::collection::Collection, Hash};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::download::staged_path;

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
    /// Where the entry was placed, so recovery can confirm the file actually
    /// reached storage (no per-file fsync is used on the hot path).
    target: PathBuf,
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

/// The entries recorded as placed into `output_dir` whose output files are
/// actually present with the expected size; empty when none are. A torn last
/// line is ignored, and an entry whose output never reached storage (e.g.
/// after a crash) is dropped so the retry places or refetches it.
pub async fn load_placed(staging: &Path, output_dir: &Path) -> Placed {
    let staging = staging.to_path_buf();
    let output_dir = output_dir.to_path_buf();
    tokio::task::spawn_blocking(move || load_placed_blocking(&staging, &output_dir))
        .await
        .unwrap_or_default()
}

fn load_placed_blocking(staging: &Path, output_dir: &Path) -> Placed {
    let Ok(journal) = std::fs::read_to_string(journal_path(staging, output_dir)) else {
        return Placed::new();
    };
    journal
        .lines()
        .filter_map(|line| serde_json::from_str::<JournalLine>(line).ok())
        .filter(|line| {
            std::fs::metadata(&line.target)
                .is_ok_and(|meta| meta.is_file() && meta.len() == line.entry.size)
        })
        .map(|line| (line.index, line.entry))
        .collect()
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
        match placed.get(&index) {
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

/// Opens the placement journal for appending, truncating any torn trailing
/// line left without a newline so subsequent records are never glued onto it.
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
    let journal_path = journal_path(staging, output_dir);
    let mut journal = open_journal(&journal_path)
        .with_context(|| format!("cannot open {}", journal_path.display()))?;
    let mut conflicts = Vec::new();
    let mut remaining: HashMap<Hash, usize> = HashMap::new();
    for (_, _, hash) in entries {
        *remaining.entry(*hash).or_default() += 1;
    }
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    let mut line_buf: Vec<u8> = Vec::with_capacity(256);

    for (index, name, hash) in entries {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), "placement stopped");
        let desired_target = get_export_path(output_dir, name)?;
        let (target, conflict) = if desired_target.exists() {
            let resolved = resolve_conflict_path(&desired_target)?;
            let conflict = ExportConflict {
                original: desired_target.to_string_lossy().to_string(),
                resolved: resolved.to_string_lossy().to_string(),
            };
            (resolved, Some(conflict))
        } else {
            (desired_target, None)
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
        let (size, source_kept) = place_file(&source, &target, move_source)
            .map_err(|cause| anyhow::anyhow!("error exporting {}: {}", name, cause))?;
        let line = JournalLine {
            index: *index,
            target: target.clone(),
            entry: PlacedEntry { size, conflict },
        };
        line_buf.clear();
        serde_json::to_writer(&mut line_buf, &line)?;
        line_buf.push(b'\n');
        if let Err(e) = journal.write_all(&line_buf) {
            // Roll back so a retry neither duplicates the file nor loses its
            // staged source.
            if source_kept {
                let _ = std::fs::remove_file(&target);
            } else {
                let _ = std::fs::rename(&target, &source);
            }
            return Err(e).with_context(|| format!("could not record {name} as placed"));
        }
        conflicts.extend(line.entry.conflict);
    }

    Ok(conflicts)
}

/// Puts the staged `source` at `target`: renamed when `move_source` is true
/// and the volume allows, otherwise published without removing `source`.
/// Returns the size and whether `source` is still in `staging`.
fn place_file(source: &Path, target: &Path, move_source: bool) -> std::io::Result<(u64, bool)> {
    if move_source {
        let size = std::fs::metadata(source)?.len();
        if std::fs::rename(source, target).is_ok() {
            return Ok((size, false));
        }
        // Most likely another volume; a copy surfaces any other cause.
    }
    // Android exports into a private per-attempt staging tree that nothing
    // else edits, so hard-linking avoids duplicating the payload on disk while
    // keeping `source` intact for offline retries.
    #[cfg(target_os = "android")]
    if !move_source {
        let size = std::fs::metadata(source)?.len();
        if std::fs::hard_link(source, target).is_ok() {
            return Ok((size, true));
        }
    }
    Ok((copy_atomically(source, target)?, true))
}

/// Copies `source` into a hidden sibling file in `target`'s directory and
/// renames it into place once complete, so an interrupted copy never leaves a
/// partial file under the final filename.
fn copy_atomically(source: &Path, target: &Path) -> std::io::Result<u64> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    let tmp = parent.join(format!(
        ".dashbeam-part-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| -> std::io::Result<u64> {
        let bytes = std::fs::copy(source, &tmp)?;
        std::fs::rename(&tmp, target)?;
        Ok(bytes)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn resolve_conflict_path(path: &Path) -> anyhow::Result<PathBuf> {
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
        let candidate = parent.join(candidate_name);
        if !candidate.exists() {
            return Ok(candidate);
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

        assert_eq!(load_placed(staging.path(), a.path()).await.len(), 1);
        assert!(load_placed(staging.path(), b.path()).await.is_empty());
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
        let placed = load_placed(staging.path(), out.path()).await;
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
        assert_eq!(load_placed(staging.path(), &with_dot).await.len(), 1);
        assert_eq!(load_placed(staging.path(), &with_slash).await.len(), 1);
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
        f.write_all(br#"{"index":99,"target":"x""#).unwrap();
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

        let placed = load_placed(staging.path(), out.path()).await;
        assert_eq!(placed.len(), 2);
        assert_eq!(placed[&0].size, 3);
        assert_eq!(placed[&1].size, 4);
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

        // Simulate a crash where the journal line survived but the output file did not.
        std::fs::remove_file(out.path().join("a.bin")).unwrap();

        assert!(load_placed(staging.path(), out.path()).await.is_empty());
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
        assert_eq!(std::fs::read(retry_out.path().join("a.bin")).unwrap(), b"alpha");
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
