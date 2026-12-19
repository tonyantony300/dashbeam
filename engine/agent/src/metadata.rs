//! Validates the paths an agent asks to send and describes them for the invite.

use anyhow::{bail, Context, Result};
use engine::FileMetadata;
use std::path::{Path, PathBuf};

/// Paths checked and measured before anything is shared.
#[derive(Debug, Clone)]
pub struct Prepared {
    /// Canonical (symlinks resolved), in the caller's order. A queued send
    /// shares exactly these, even if a symlink is retargeted while it waits.
    pub paths: Vec<PathBuf>,
    /// Top-level names, one per path.
    pub file_names: Vec<String>,
    /// Regular files, counting those inside directories.
    pub file_count: u32,
    pub total_size: u64,
    pub metadata: FileMetadata,
}

/// Relative paths join `cwd` (the caller's, not the daemon's). Every path must
/// exist; directories are walked for the file count and size. With `allowed`,
/// each resolved path must sit inside one of those folders.
pub fn prepare_paths(
    paths: &[PathBuf],
    cwd: &Path,
    allowed: Option<&[PathBuf]>,
) -> Result<Prepared> {
    if paths.is_empty() {
        bail!("no paths to send");
    }
    let mut out = Vec::with_capacity(paths.len());
    let mut file_names = Vec::with_capacity(paths.len());
    let (mut file_count, mut total_size) = (0u64, 0u64);
    // The importer shares each real path once, so count it once too.
    let mut seen = std::collections::HashSet::new();
    for p in paths {
        let abs = std::path::absolute(cwd.join(p))
            .with_context(|| format!("resolve path {}", p.display()))?;
        let meta = match std::fs::metadata(&abs) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                bail!("path not found: {}", abs.display())
            }
            Err(e) => return Err(e).with_context(|| format!("read {}", abs.display())),
        };
        // The importer shares and names the canonical path (a symlink's target).
        let real = abs
            .canonicalize()
            .with_context(|| format!("resolve path {}", abs.display()))?;
        if let Some(roots) = allowed {
            check_allowed(&real, roots)?;
        }
        if !seen.insert(real.clone()) {
            continue;
        }
        if meta.is_dir() {
            let (n, bytes) = walk(&real)?;
            file_count += n;
            total_size += bytes;
        } else if meta.is_file() {
            file_count += 1;
            total_size += meta.len();
        } else {
            bail!("not a regular file or directory: {}", abs.display());
        }
        file_names.push(
            real.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| real.display().to_string()),
        );
        out.push(real);
    }
    let file_name = match file_names.as_slice() {
        [one] => one.clone(),
        many => format!("{} items", many.len()),
    };
    let metadata = FileMetadata {
        file_name,
        item_count: u32::try_from(out.len()).unwrap_or(u32::MAX),
        size: total_size,
        thumbnail: None,
        mime_type: None,
        items: None,
        kind: None,
        text_preview: None,
    };
    Ok(Prepared {
        paths: out,
        file_names,
        file_count: u32::try_from(file_count).unwrap_or(u32::MAX),
        total_size,
        metadata,
    })
}

/// Fails if a prepared path no longer resolves to itself: a folder on it was
/// swapped for a symlink (or removed) while the send waited in its queue.
pub fn check_unchanged(paths: &[PathBuf]) -> Result<()> {
    for p in paths {
        match p.canonicalize() {
            Ok(now) if &now == p => {}
            _ => bail!("{} changed while the send was queued", p.display()),
        }
    }
    Ok(())
}

/// Fails unless `real` (already canonical) is inside one of `roots`. Roots are
/// resolved here, so a missing one matches nothing.
fn check_allowed(real: &Path, roots: &[PathBuf]) -> Result<()> {
    let inside = roots
        .iter()
        .filter_map(|r| r.canonicalize().ok())
        .any(|root| real.starts_with(root));
    if !inside {
        bail!(
            "{} is outside the folders this node lets agents send from (mcp_allowed_paths)",
            real.display()
        );
    }
    Ok(())
}

/// `(regular files, bytes)` under `dir`, by the importer's rules: symlinks
/// inside the folder and partial-download stores are not shared, so not counted.
fn walk(dir: &Path) -> Result<(u64, u64)> {
    let (mut count, mut bytes) = (0, 0);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).with_context(|| format!("read {}", d.display()))? {
            let entry = entry.with_context(|| format!("read {}", d.display()))?;
            let ty = entry.file_type()?;
            if ty.is_dir() {
                if engine::partial_store_hash(&entry.path()).is_none() {
                    stack.push(entry.path());
                }
            } else if ty.is_file() {
                count += 1;
                bytes += entry.metadata()?.len();
            }
        }
    }
    Ok((count, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_path_errors_with_path() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope.txt");
        let err = prepare_paths(std::slice::from_ref(&missing), dir.path(), None).unwrap_err();
        let msg = format!("{err:#}");
        assert!(msg.contains("path not found"), "{msg}");
        assert!(msg.contains(&missing.display().to_string()), "{msg}");
    }

    /// The importer shares a symlink under its target's name, so that is
    /// the name to advertise.
    #[cfg(unix)]
    #[test]
    fn symlink_is_named_after_its_target() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("real.txt"), b"hello").unwrap();
        std::os::unix::fs::symlink(dir.path().join("real.txt"), dir.path().join("alias.txt"))
            .unwrap();
        let p = prepare_paths(&[PathBuf::from("alias.txt")], dir.path(), None).unwrap();
        assert_eq!(p.file_names, vec!["real.txt".to_string()]);
        assert_eq!(p.metadata.file_name, "real.txt");
    }

    #[test]
    fn relative_path_resolves_against_cwd() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.txt"), b"hello").unwrap();
        let p = prepare_paths(&[PathBuf::from("a.txt")], dir.path(), None).unwrap();
        assert_eq!(p.paths, vec![dir.path().join("a.txt").canonicalize().unwrap()]);
        assert!(p.paths[0].is_absolute());
        assert_eq!(p.file_names, vec!["a.txt".to_string()]);
        assert_eq!((p.file_count, p.total_size), (1, 5));
        assert_eq!(p.metadata.file_name, "a.txt");
        assert_eq!((p.metadata.item_count, p.metadata.size), (1, 5));

        // Relative to the caller's cwd, not the process's.
        let other = tempfile::tempdir().unwrap();
        let err = prepare_paths(&[PathBuf::from("a.txt")], other.path(), None).unwrap_err();
        assert!(format!("{err:#}").contains(&other.path().join("a.txt").display().to_string()));
    }

    #[test]
    fn directory_counts_files_and_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("docs");
        std::fs::create_dir_all(root.join("sub/deeper")).unwrap();
        std::fs::write(root.join("one.txt"), b"1234").unwrap();
        std::fs::write(root.join("sub/two.txt"), b"123456").unwrap();
        std::fs::write(root.join("sub/deeper/three.bin"), [0u8; 10]).unwrap();
        std::fs::create_dir(root.join("empty")).unwrap();
        let extra = dir.path().join("extra.txt");
        std::fs::write(&extra, b"xy").unwrap();

        let p = prepare_paths(std::slice::from_ref(&root), dir.path(), None).unwrap();
        assert_eq!((p.file_count, p.total_size), (3, 20));
        assert_eq!(p.file_names, vec!["docs".to_string()]);
        assert_eq!(p.metadata.file_name, "docs");
        assert_eq!((p.metadata.item_count, p.metadata.size), (1, 20));

        let p = prepare_paths(&[root, extra], dir.path(), None).unwrap();
        assert_eq!((p.file_count, p.total_size), (4, 22));
        assert_eq!(p.file_names, vec!["docs".to_string(), "extra.txt".into()]);
        assert_eq!(p.metadata.file_name, "2 items");
        assert_eq!((p.metadata.item_count, p.metadata.size), (2, 22));
        assert!(p.metadata.thumbnail.is_none() && p.metadata.items.is_none());
    }

    /// Counts what the importer shares: each path once, no partial stores.
    #[test]
    fn counts_match_what_is_shared() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("docs");
        let store = root.join(format!(".dashbeam-recv-{}", "a".repeat(64)));
        std::fs::create_dir_all(&store).unwrap();
        std::fs::write(root.join("a.txt"), b"12345").unwrap();
        std::fs::write(store.join("blob"), [0u8; 100]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("a.txt"), root.join("b.txt")).unwrap();

        let p = prepare_paths(&[root.clone(), root.clone()], dir.path(), None).unwrap();
        assert_eq!((p.file_count, p.total_size), (1, 5));
        assert_eq!(p.file_names, vec!["docs".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn special_file_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let sock = dir.path().join("s.sock");
        let _listener = std::os::unix::net::UnixListener::bind(&sock).unwrap();
        let err = prepare_paths(std::slice::from_ref(&sock), dir.path(), None).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!("not a regular file or directory: {}", sock.display())
        );
    }

    #[test]
    fn empty_path_list_errors() {
        let dir = tempfile::tempdir().unwrap();
        assert!(prepare_paths(&[], dir.path(), None).is_err());
    }

    /// A queued send keeps the target it was checked against, so retargeting
    /// the symlink while it waits changes nothing.
    #[cfg(unix)]
    #[test]
    fn symlink_is_pinned_to_its_target() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("real.txt"), b"hello").unwrap();
        std::fs::write(dir.path().join("other.txt"), b"secret").unwrap();
        let link = dir.path().join("alias.txt");
        std::os::unix::fs::symlink(dir.path().join("real.txt"), &link).unwrap();
        let p = prepare_paths(std::slice::from_ref(&link), dir.path(), None).unwrap();
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(dir.path().join("other.txt"), &link).unwrap();
        let real = dir.path().join("real.txt").canonicalize().unwrap();
        assert_eq!(p.paths, vec![real]);
    }

    #[test]
    fn allowed_paths_admit_only_their_folders() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("ok");
        std::fs::create_dir(&ok).unwrap();
        std::fs::write(ok.join("a.txt"), b"1").unwrap();
        std::fs::write(dir.path().join("b.txt"), b"2").unwrap();
        let roots = vec![ok.clone(), dir.path().join("missing")];

        let p = prepare_paths(&[PathBuf::from("ok/a.txt")], dir.path(), Some(&roots)).unwrap();
        assert_eq!(p.file_names, vec!["a.txt".to_string()]);
        prepare_paths(std::slice::from_ref(&ok), dir.path(), Some(&roots)).unwrap();

        for outside in ["b.txt", "ok/../b.txt"] {
            let err = prepare_paths(&[PathBuf::from(outside)], dir.path(), Some(&roots))
                .unwrap_err()
                .to_string();
            assert!(err.contains("mcp_allowed_paths"), "{outside}: {err}");
        }
        // No folders at all admits nothing.
        assert!(prepare_paths(&[PathBuf::from("ok/a.txt")], dir.path(), Some(&[])).is_err());
    }

    /// A symlink inside an allowed folder can't reach a file outside it.
    #[cfg(unix)]
    #[test]
    fn allowed_paths_follow_symlinks_to_their_target() {
        let dir = tempfile::tempdir().unwrap();
        let ok = dir.path().join("ok");
        std::fs::create_dir(&ok).unwrap();
        std::fs::write(dir.path().join("secret.txt"), b"s").unwrap();
        std::os::unix::fs::symlink(dir.path().join("secret.txt"), ok.join("link.txt")).unwrap();
        let roots = vec![ok.clone()];
        let err = prepare_paths(&[ok.join("link.txt")], dir.path(), Some(&roots)).unwrap_err();
        assert!(err.to_string().contains("mcp_allowed_paths"), "{err}");
    }

    /// A folder swapped for a symlink while queued is caught before sharing.
    #[cfg(unix)]
    #[test]
    fn swapped_folder_is_caught_before_sharing() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        std::fs::write(sub.join("a.txt"), b"ok").unwrap();
        let elsewhere = dir.path().join("elsewhere");
        std::fs::create_dir(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("a.txt"), b"secret").unwrap();

        let p = prepare_paths(&[sub.join("a.txt")], dir.path(), None).unwrap();
        check_unchanged(&p.paths).unwrap();
        std::fs::rename(&sub, dir.path().join("old")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &sub).unwrap();
        let err = check_unchanged(&p.paths).unwrap_err().to_string();
        assert!(err.contains("changed while the send was queued"), "{err}");
    }
}
