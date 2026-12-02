//! Native filesystem export: iroh-blobs collection → directory on disk.

use iroh_blobs::{
    api::{
        blobs::{ExportMode, ExportOptions, ExportProgressItem},
        Store,
    },
    format::collection::Collection,
};
use n0_future::StreamExt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportConflict {
    pub original: String,
    pub resolved: String,
}

/// What to do with a received file whose name is already taken. Keep-both is
/// the default: nothing is overwritten unless the user chose `Replace`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConflictPolicy {
    #[default]
    KeepBoth,
    Replace,
}

/// Names in `collection` that already exist as files under `output_dir`,
/// checked before anything is written so the user can choose.
pub fn find_conflicts(collection: &Collection, output_dir: &Path) -> anyhow::Result<Vec<String>> {
    let mut names = Vec::new();
    for (name, _) in collection.iter() {
        if get_export_path(output_dir, name)?.is_file() {
            names.push(name.clone());
        }
    }
    Ok(names)
}

/// Export a collection into `output_dir`, resolving filename conflicts by
/// `policy`. Returns the files that were renamed (kept both).
///
/// `Replace` only applies to the names in `shown` (the conflicts the user
/// answered for); any other name that collides is kept under a free name.
/// Every file is exported under a free name first. Originals are replaced only
/// after all exports succeeded, so a failed export leaves them untouched. On
/// failure the free-name copies are removed, unless a blob was moved out of the
/// store: then a copy may hold the only copy of the data, so they are kept.
/// Only regular files are replaced; a folder in the way is kept and the file renamed.
///
/// `ExportMode::TryReference` moves each blob out of the store instead of
/// copying it. Only ask for it when the store is on the destination's volume:
/// it is then a rename, so the payload never exists twice.
pub async fn export_to_directory(
    db: &Store,
    collection: Collection,
    output_dir: &Path,
    mode: ExportMode,
    policy: ConflictPolicy,
    shown: &[String],
) -> anyhow::Result<Vec<ExportConflict>> {
    let mut conflicts = Vec::new();
    // (name, free-name copy, original) for every file to swap in at the end.
    let mut swaps: Vec<(String, PathBuf, PathBuf)> = Vec::new();
    // Free-name copies written by this call, and whether a blob left the store.
    let mut copies: Vec<PathBuf> = Vec::new();
    let mut moved_any = false;
    let filled: anyhow::Result<()> = async {
        for (name, hash) in collection.iter() {
            let desired_target = get_export_path(output_dir, name)?;
            let mut replace = None;
            let renamed = desired_target.exists();
            let target = if renamed {
                let resolved = resolve_conflict_path(&desired_target)?;
                if policy == ConflictPolicy::Replace
                    && desired_target.is_file()
                    && shown.contains(name)
                {
                    replace = Some(desired_target);
                } else {
                    conflicts.push(ExportConflict {
                        original: desired_target.to_string_lossy().to_string(),
                        resolved: resolved.to_string_lossy().to_string(),
                    });
                }
                resolved
            } else {
                desired_target
            };

            if renamed {
                copies.push(target.clone());
            }
            if let Some(parent) = target.parent() {
                tokio::fs::create_dir_all(parent).await.map_err(|e| {
                    anyhow::anyhow!("failed creating export parent {}: {}", parent.display(), e)
                })?;
            }

            let moved = mode == ExportMode::TryReference
                && match export_blob(db, *hash, &target, mode).await {
                    Ok(()) => true,
                    // A failed move leaves the blob in the store (e.g. the target
                    // sits behind a mount point), so a plain copy can still succeed.
                    Err(cause) => {
                        tracing::warn!("could not move {name} into place, copying: {cause}");
                        false
                    }
                };
            moved_any |= moved;
            if !moved {
                export_blob(db, *hash, &target, ExportMode::Copy)
                    .await
                    .map_err(|cause| anyhow::anyhow!("error exporting {}: {}", name, cause))?;
            }

            if let Some(original) = replace {
                swaps.push((name.clone(), target, original));
            }
        }
        Ok(())
    }
    .await;
    if let Err(err) = filled {
        // Once a blob has moved out of the store, a copy may be the only one left.
        if !moved_any {
            for copy in &copies {
                let _ = std::fs::remove_file(copy);
            }
        }
        return Err(err);
    }

    // Every export succeeded; now swap each copy over its original. Replaces in
    // place on every platform (MoveFileEx on Windows).
    for (name, target, original) in swaps {
        if let Err(cause) = std::fs::rename(&target, &original) {
            tracing::warn!("could not replace {name}, keeping both: {cause}");
            conflicts.push(ExportConflict {
                original: original.to_string_lossy().to_string(),
                resolved: target.to_string_lossy().to_string(),
            });
        }
    }

    Ok(conflicts)
}

async fn export_blob(
    db: &Store,
    hash: iroh_blobs::Hash,
    target: &Path,
    mode: ExportMode,
) -> Result<(), String> {
    let mut stream = db
        .export_with_opts(ExportOptions {
            hash,
            target: target.to_path_buf(),
            mode,
        })
        .stream()
        .await;

    // Only `Done` proves the file was written: a stream that just ends means
    // the export task died, and the caller deletes the store on success.
    while let Some(item) = stream.next().await {
        match item {
            ExportProgressItem::Done => return Ok(()),
            ExportProgressItem::Error(cause) => return Err(cause.to_string()),
            _ => {}
        }
    }
    Err("export ended before it completed".to_string())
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
    fn find_conflicts_lists_only_names_taken_by_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("taken.txt"), b"x").unwrap();
        std::fs::create_dir(dir.path().join("folder")).unwrap();
        let hash = iroh_blobs::Hash::new(b"payload");
        let collection: Collection = [("taken.txt", hash), ("free.txt", hash), ("folder", hash)]
            .into_iter()
            .collect();
        assert_eq!(
            find_conflicts(&collection, dir.path()).unwrap(),
            vec!["taken.txt".to_string()]
        );
    }

    #[test]
    fn get_export_path_allows_normal() {
        let p = get_export_path(Path::new("/tmp/test"), "subdir/file.txt").unwrap();
        assert_eq!(p, PathBuf::from("/tmp/test/subdir/file.txt"));
    }

    #[tokio::test]
    async fn a_failed_copy_export_removes_its_free_name_copies() {
        let dir = tempfile::tempdir().unwrap();
        let db = iroh_blobs::store::mem::MemStore::new();
        let notes = db.add_slice(b"new notes").await.unwrap().hash;
        let b = db.add_slice(b"new b").await.unwrap().hash;
        std::fs::create_dir_all(dir.path().join("pkg")).unwrap();
        std::fs::write(dir.path().join("pkg").join("notes.txt"), b"old notes").unwrap();
        // A file where the folder `sub` must go makes that export fail.
        std::fs::write(dir.path().join("pkg").join("sub"), b"not a folder").unwrap();
        let collection: Collection = [("pkg/notes.txt", notes), ("pkg/sub/b.txt", b)]
            .into_iter()
            .collect();

        let result = export_to_directory(
            &db,
            collection,
            dir.path(),
            ExportMode::Copy,
            ConflictPolicy::Replace,
            &["pkg/notes.txt".to_string()],
        )
        .await;

        assert!(result.is_err());
        assert!(
            !dir.path().join("pkg").join("notes (1).txt").exists(),
            "the copy made before the failure is removed"
        );
        assert_eq!(
            std::fs::read(dir.path().join("pkg").join("notes.txt")).unwrap(),
            b"old notes"
        );
    }
}
