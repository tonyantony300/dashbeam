//! Text typed into the app, staged as a `.txt` file so it shares like any
//! other path. Each item gets its own directory under the temp dir, which is
//! what makes two items with the same first line distinct paths.

use std::path::{Path, PathBuf};

use crate::storage::{temp_dir, TEXT_DIR_PREFIX};

const MAX_NAME_CHARS: usize = 40;
const FALLBACK_NAME: &str = "Message";

/// File name for a text item: its first non-empty line, made safe for every
/// platform's filesystem. A receiver that saves the text sees this name.
pub fn text_item_file_name(text: &str) -> String {
    let first_line = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();

    let cleaned: String = first_line
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    // Collapse the gaps the replacements left, then cap on characters.
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let capped: String = collapsed.chars().take(MAX_NAME_CHARS).collect();
    // Windows rejects trailing dots and spaces; a leading dot hides the file.
    let stem = capped.trim_matches(|c: char| c == '.' || c == ' ');

    let stem = if stem.is_empty() || is_windows_reserved(stem) {
        FALLBACK_NAME
    } else {
        stem
    };
    format!("{stem}.txt")
}

fn is_windows_reserved(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (upper.len() == 4
            && (upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.ends_with(|c: char| c.is_ascii_digit()))
}

/// Writes `text` to a fresh file under the temp dir and returns its path.
pub fn create_text_item(text: &str) -> std::io::Result<PathBuf> {
    let dir = temp_dir().join(format!(
        "{TEXT_DIR_PREFIX}{}",
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(text_item_file_name(text));
    if let Err(e) = std::fs::write(&path, text) {
        let _ = std::fs::remove_dir_all(&dir);
        return Err(e);
    }
    Ok(path)
}

/// Whether `path` is a file this module staged: `<temp>/.dashbeam-text-*/x`.
pub fn is_text_item(path: &Path) -> bool {
    let Some(dir) = path.parent() else {
        return false;
    };
    let named_ours = dir
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(TEXT_DIR_PREFIX));
    named_ours && dir.parent() == Some(temp_dir().as_path())
}

/// Deletes a staged text item. Paths come from the UI, so anything that is
/// not one of ours is left alone.
pub fn remove_text_item(path: &Path) -> bool {
    if !is_text_item(path) {
        return false;
    }
    path.parent()
        .is_some_and(|dir| std::fs::remove_dir_all(dir).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_comes_from_the_first_non_empty_line() {
        assert_eq!(
            text_item_file_name("\n\n  Founder Mode  \nbody"),
            "Founder Mode.txt"
        );
    }

    #[test]
    fn name_strips_path_and_reserved_characters() {
        assert_eq!(
            text_item_file_name("https://example.com/a?b=1"),
            "https example.com a b=1.txt"
        );
        assert_eq!(text_item_file_name("..\\..\\evil"), "evil.txt");
        assert_eq!(text_item_file_name("a\tb\u{7}c"), "a b c.txt");
    }

    #[test]
    fn name_is_capped_on_characters_not_bytes() {
        let name = text_item_file_name(&"é".repeat(100));
        assert_eq!(name, format!("{}.txt", "é".repeat(MAX_NAME_CHARS)));
    }

    #[test]
    fn unusable_names_fall_back() {
        assert_eq!(text_item_file_name(""), "Message.txt");
        assert_eq!(text_item_file_name("   \n  "), "Message.txt");
        assert_eq!(text_item_file_name("..."), "Message.txt");
        assert_eq!(text_item_file_name("con"), "Message.txt");
        assert_eq!(text_item_file_name("LPT1"), "Message.txt");
        assert_eq!(text_item_file_name("???"), "Message.txt");
    }

    #[test]
    fn create_then_remove_round_trips() {
        let path = create_text_item("hello\nworld").expect("create");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello\nworld");
        assert_eq!(path.file_name().unwrap(), "hello.txt");
        assert!(is_text_item(&path));

        // Same first line, different item: the directory keeps them apart.
        let twin = create_text_item("hello\nagain").expect("create");
        assert_ne!(path, twin);

        assert!(remove_text_item(&path));
        assert!(!path.exists());
        assert!(!path.parent().unwrap().exists());
        assert!(remove_text_item(&twin));
    }

    #[test]
    fn remove_refuses_paths_it_did_not_create() {
        let dir = tempfile::tempdir().unwrap();
        let outside = dir.path().join("note.txt");
        std::fs::write(&outside, "keep").unwrap();
        assert!(!remove_text_item(&outside));
        assert!(outside.exists());

        // Right prefix, wrong place.
        let lookalike = dir.path().join(format!("{TEXT_DIR_PREFIX}x"));
        std::fs::create_dir_all(&lookalike).unwrap();
        let inside = lookalike.join("note.txt");
        std::fs::write(&inside, "keep").unwrap();
        assert!(!remove_text_item(&inside));
        assert!(inside.exists());
    }
}
