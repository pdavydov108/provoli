//! The recent-files list, persisted as yaml (task 021), on the
//! shared store mechanics (task 149).

use std::path::{Path, PathBuf};

use super::store;

/// The maximum number of recent files kept.
const MAX_RECENTS: usize = 5;

/// The default recents file: `$HOME/.config/provoli/recents.yaml`. With
/// `HOME` unset (never, on a Linux desktop) the path is CWD-relative.
pub fn default_file() -> PathBuf {
    store::default_file("recents.yaml")
}

/// The recent files in `file`, newest first. A missing file or
/// directory returns an empty list; a corrupt or unreadable file is
/// logged and returns an empty list, too.
pub fn load(file: &Path) -> Vec<PathBuf> {
    store::read_yaml(file, "recents")
}

/// Record `path` as the most recent file in `file`: it moves to the
/// front, duplicates are dropped, and only the `MAX_RECENTS` newest
/// entries are kept. A path that is not valid UTF-8 cannot be stored in
/// yaml: it is skipped with a logged error, `file` left untouched.
pub fn add(file: &Path, path: &Path) {
    if store::store_key(path, "recents", "recorded").is_none() {
        return;
    }
    let mut entries = load(file);
    entries.retain(|entry| entry != path);
    entries.insert(0, path.to_path_buf());
    entries.truncate(MAX_RECENTS);
    store::write_yaml(file, "recents", &entries);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recents file in the system temp dir, unique to `test`, never
    /// the real `$HOME` — removed first (a leftover from a crashed run)
    /// and after the test.
    fn temp_file(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "provoli-recents-{test}-{}.yaml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn finish(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    /// The entries of `path` as strings, for comparison against
    /// literals.
    fn entries(path: &Path) -> Vec<String> {
        load(path)
            .iter()
            .map(|entry| entry.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn recents_cap() {
        let path = temp_file("cap");
        for index in 0..7 {
            let entry = PathBuf::from(format!("/tmp/provoli-pdf-{index}.pdf"));
            add(&path, &entry);
        }
        assert_eq!(
            entries(&path),
            vec![
                "/tmp/provoli-pdf-6.pdf",
                "/tmp/provoli-pdf-5.pdf",
                "/tmp/provoli-pdf-4.pdf",
                "/tmp/provoli-pdf-3.pdf",
                "/tmp/provoli-pdf-2.pdf",
            ]
        );
        finish(&path);
    }

    #[test]
    fn recents_dedup() {
        let path = temp_file("dedup");
        add(&path, Path::new("/tmp/provoli-a.pdf"));
        add(&path, Path::new("/tmp/provoli-b.pdf"));
        add(&path, Path::new("/tmp/provoli-c.pdf"));
        add(&path, Path::new("/tmp/provoli-a.pdf"));
        // Re-adding a moves it to the front; the rest keep their
        // recency order — c was opened after b.
        assert_eq!(
            entries(&path),
            vec![
                "/tmp/provoli-a.pdf",
                "/tmp/provoli-c.pdf",
                "/tmp/provoli-b.pdf",
            ]
        );
        finish(&path);
    }

    #[test]
    fn recents_corrupt() {
        let path = temp_file("corrupt");
        std::fs::write(&path, b"not: [a valid recents file").expect("corrupt file writes");
        assert!(load(&path).is_empty());
        // A later add recovers: the list now holds just the new entry.
        add(&path, Path::new("/tmp/provoli-recovered.pdf"));
        assert_eq!(entries(&path), vec!["/tmp/provoli-recovered.pdf"]);
        finish(&path);
    }

    #[test]
    fn recents_missing_file() {
        // Neither the file nor its parent directory exists.
        let path = std::env::temp_dir().join(format!(
            "provoli-recents-missing-{}-no-such-dir/recents.yaml",
            std::process::id()
        ));
        assert!(load(&path).is_empty());
    }

    #[test]
    fn recents_empty_file() {
        let path = temp_file("empty");
        std::fs::write(&path, b"").expect("empty file writes");
        assert!(load(&path).is_empty());
        finish(&path);
    }

    #[test]
    fn recents_add_creates_the_parent_directory() {
        let path = std::env::temp_dir().join(format!(
            "provoli-recents-dir-{}-new-dir/recents.yaml",
            std::process::id()
        ));
        add(&path, Path::new("/tmp/provoli-new-dir.pdf"));
        assert_eq!(entries(&path), vec!["/tmp/provoli-new-dir.pdf"]);
        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[test]
    fn recents_add_non_utf8_path_is_skipped() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = temp_file("non-utf8");
        add(&path, Path::new("/tmp/provoli-valid.pdf"));
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // recorded nowhere, the existing entry untouched.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        add(&path, invalid);
        assert_eq!(entries(&path), vec!["/tmp/provoli-valid.pdf"]);
        finish(&path);
    }

    #[test]
    fn recents_default_file() {
        let default = default_file();
        assert!(
            default.ends_with(".config/provoli/recents.yaml"),
            "default is under $HOME: {default:?}"
        );
    }
}
