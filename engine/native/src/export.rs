//! Native filesystem export: staged files → their names under the destination.
//!
//! Skipping `fsync` on placed files (and their parent directories) is
//! deliberate: per-file fsync latency is what made many-file receives slow.

use anyhow::Context;
use iroh_blobs::{format::collection::Collection, Hash};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::download::staged_path;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportConflict {
    pub original: String,
    pub resolved: String,
}

/// Moves the files staged in `staging` into `output_dir` under their
/// collection names, resolving filename conflicts when needed.
///
/// A staged file is renamed into place, so the payload never exists twice;
/// across volumes (the temp-dir fallback) it is copied. A blob listed under
/// several names is copied from the staged file for each but the last name,
/// which gets the staged file itself.
///
/// Setting `stop` ends placement before the next file. The future may be
/// dropped, but the placement it started runs on until it stops, so await it
/// after setting `stop`.
pub async fn move_into_place(
    staging: &Path,
    collection: &Collection,
    output_dir: &Path,
    stop: Arc<AtomicBool>,
) -> anyhow::Result<Vec<ExportConflict>> {
    let staging = staging.to_path_buf();
    let output_dir = output_dir.to_path_buf();
    let entries: Vec<(String, Hash)> = collection
        .iter()
        .map(|(name, hash)| (name.clone(), *hash))
        .collect();
    tokio::task::spawn_blocking(move || place_all(&staging, &entries, &output_dir, &stop))
        .await
        .context("export panicked")?
}

fn place_all(
    staging: &Path,
    entries: &[(String, Hash)],
    output_dir: &Path,
    stop: &AtomicBool,
) -> anyhow::Result<Vec<ExportConflict>> {
    let mut conflicts = Vec::new();
    let mut remaining: HashMap<Hash, usize> = HashMap::new();
    for (_, hash) in entries {
        *remaining.entry(*hash).or_default() += 1;
    }
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();

    for (name, hash) in entries {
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
        // output the user may already be changing.
        let copies_left = remaining.entry(*hash).or_default();
        *copies_left -= 1;
        let move_source = *copies_left == 0;
        let source = staged_path(staging, hash);
        place_file(staging, &source, &target, move_source)
            .map_err(|cause| anyhow::anyhow!("error exporting {}: {}", name, cause))?;
        conflicts.extend(conflict);
    }

    Ok(conflicts)
}

/// Puts the staged `source` at `target`: renamed when `move_source` is true
/// and the volume allows, otherwise copied without removing `source`.
fn place_file(
    staging: &Path,
    source: &Path,
    target: &Path,
    move_source: bool,
) -> std::io::Result<()> {
    if move_source {
        if std::fs::rename(source, target).is_ok() {
            return Ok(());
        }
        // Most likely another volume; a copy surfaces any other cause.
    }
    // Android exports into a private per-attempt staging tree that nothing
    // else edits, so hard-linking duplicate blobs avoids duplicating bytes.
    #[cfg(target_os = "android")]
    if !move_source && std::fs::hard_link(source, target).is_ok() {
        return Ok(());
    }
    // When staging lives on the same volume as `target`, copy inside `staging`
    // and rename into place: atomic, and if the process dies mid-copy the temp
    // file stays inside the staging dir where the launch sweep cleans it up.
    if !move_source && copy_via_staging(staging, source, target).is_ok() {
        return Ok(());
    }
    copy_to_target(source, target)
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
