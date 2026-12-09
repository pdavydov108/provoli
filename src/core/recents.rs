//! The recent-files list, persisted as yaml (task 021), on the
//! shared store mechanics (task 149).
//!
//! Each entry carries the document's content fingerprint (task 156)
//! as its identity, so relocating or renaming the file does not
//! orphan its recents slot: recording an open whose path is absent
//! from the list falls back to a fingerprint scan and re-keys the
//! matched entry to the current path. Entries written before the
//! fingerprint (a bare list of paths) still read, and the list's next
//! write normalizes them to the fingerprinted shape.

use std::path::{Path, PathBuf};

use super::store;

/// The maximum number of recent files kept.
const MAX_RECENTS: usize = 5;

/// The default recents file: `$HOME/.config/provoli/recents.yaml`. With
/// `HOME` unset (never, on a Linux desktop) the path is CWD-relative.
pub fn default_file() -> PathBuf {
    store::default_file("recents.yaml")
}

/// One document's entry in the store: the fingerprinted shape (task
/// 156) or the bare path the pre-fingerprint versions wrote (task
/// 021). The legacy shape reads as an entry like any other, and the
/// list's next write makes it the fingerprinted one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum Entry {
    /// The pre-fingerprint shape: a bare path.
    Legacy(PathBuf),
    /// The fingerprinted shape: the path plus the document's
    /// identity. A `None` fingerprint (the file could not be read at
    /// open, or a legacy entry migrated) keeps the entry findable by
    /// path only.
    Current {
        /// The document's path.
        path: PathBuf,
        /// The document's content fingerprint (`core::fingerprint`).
        fingerprint: Option<String>,
    },
}

impl Entry {
    /// The entry's path, whichever shape it holds.
    fn path(&self) -> &Path {
        match self {
            Entry::Legacy(path) => path,
            Entry::Current { path, .. } => path,
        }
    }

    /// The entry in the fingerprinted shape (task 156): a legacy path
    /// becomes a `Current` entry carrying no fingerprint of its own;
    /// anything else is itself.
    fn into_current(self) -> Entry {
        match self {
            Entry::Legacy(path) => Entry::Current {
                path,
                fingerprint: None,
            },
            current => current,
        }
    }
}

/// The recent files in `file`, newest first. A missing file or
/// directory returns an empty list; a corrupt or unreadable file is
/// logged and returns an empty list, too. The entries' fingerprints
/// stay out: the File menu shows paths.
pub fn load(file: &Path) -> Vec<PathBuf> {
    entries(file)
        .iter()
        .map(|entry| entry.path().to_path_buf())
        .collect()
}

/// The store's raw entries: the fingerprinted shape and the legacy
/// paths alike (task 156). The read policy is the store's (task 149).
fn entries(file: &Path) -> Vec<Entry> {
    store::read_yaml(file, "recents")
}

/// Record `path` as the most recent file in `file`, under
/// `fingerprint` as the entry's identity (task 156): it moves to the
/// front — a re-record refreshes the path's own entry, and a path
/// miss whose fingerprint matches another entry re-keys that entry to
/// this path, so a relocated document keeps its slot — and only the
/// `MAX_RECENTS` newest entries are kept. The write normalizes the
/// list's shape: legacy paths leave as `Current` entries carrying no
/// fingerprint. A path that is not valid UTF-8 cannot be stored in
/// yaml: it is skipped with a logged error, `file` left untouched.
pub fn add(file: &Path, path: &Path, fingerprint: Option<&str>) {
    let Some(key) = store::store_key(path, "recents", "recorded") else {
        return;
    };
    let mut list = entries(file);
    // The path's own entry first: a re-open moves it to the front and
    // refreshes the fingerprint (a re-saved document gets a new one).
    if let Some(index) = list.iter().position(|entry| entry.path() == Path::new(key)) {
        list.remove(index);
    } else if let Some(fingerprint) = fingerprint {
        // A path miss: the document may have moved or been renamed
        // (task 156), so its entry follows the fingerprint to this
        // path — the old path's entry goes with the move. A `None`
        // fingerprint never matches: the entry stays path-only.
        if let Some(index) = list.iter().position(|entry| {
            matches!(entry, Entry::Current { fingerprint: Some(f), .. } if f == fingerprint)
        }) {
            list.remove(index);
        }
    }
    list.insert(
        0,
        Entry::Current {
            path: PathBuf::from(key),
            fingerprint: fingerprint.map(str::to_owned),
        },
    );
    let list = list
        .into_iter()
        .map(Entry::into_current)
        .take(MAX_RECENTS)
        .collect::<Vec<_>>();
    store::write_yaml(file, "recents", &list);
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

    /// The listed paths as strings, for comparison against literals.
    fn listed(path: &Path) -> Vec<String> {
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
            add(&path, &entry, None);
        }
        assert_eq!(
            listed(&path),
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
        add(&path, Path::new("/tmp/provoli-a.pdf"), None);
        add(&path, Path::new("/tmp/provoli-b.pdf"), None);
        add(&path, Path::new("/tmp/provoli-c.pdf"), None);
        add(&path, Path::new("/tmp/provoli-a.pdf"), None);
        // Re-adding a moves it to the front; the rest keep their
        // recency order — c was opened after b.
        assert_eq!(
            listed(&path),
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
        add(&path, Path::new("/tmp/provoli-recovered.pdf"), None);
        assert_eq!(listed(&path), vec!["/tmp/provoli-recovered.pdf"]);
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
        add(&path, Path::new("/tmp/provoli-new-dir.pdf"), None);
        assert_eq!(listed(&path), vec!["/tmp/provoli-new-dir.pdf"]);
        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[test]
    fn recents_add_non_utf8_path_is_skipped() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = temp_file("non-utf8");
        add(&path, Path::new("/tmp/provoli-valid.pdf"), None);
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // recorded nowhere, the existing entry untouched.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        add(&path, invalid, None);
        assert_eq!(listed(&path), vec!["/tmp/provoli-valid.pdf"]);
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

    #[test]
    fn add_records_the_fingerprint() {
        let path = temp_file("fingerprint");
        add(&path, Path::new("/tmp/provoli-a.pdf"), Some("fp-1"));
        assert_eq!(
            entries(&path),
            vec![Entry::Current {
                path: PathBuf::from("/tmp/provoli-a.pdf"),
                fingerprint: Some("fp-1".to_string()),
            }]
        );
        // The flattened view is unchanged by the fingerprint.
        assert_eq!(listed(&path), vec!["/tmp/provoli-a.pdf"]);
        finish(&path);
    }

    #[test]
    fn a_relocated_document_takes_its_slot_with_it() {
        let path = temp_file("relocate");
        add(&path, Path::new("/tmp/provoli-old.pdf"), Some("fp-1"));
        add(&path, Path::new("/tmp/provoli-other.pdf"), Some("fp-2"));
        // The document moves: opening it at the new path re-keys its
        // entry — the new path takes the front, the old path is gone.
        add(&path, Path::new("/tmp/provoli-new.pdf"), Some("fp-1"));
        assert_eq!(
            listed(&path),
            vec!["/tmp/provoli-new.pdf", "/tmp/provoli-other.pdf"]
        );
        assert_eq!(
            entries(&path),
            vec![
                Entry::Current {
                    path: PathBuf::from("/tmp/provoli-new.pdf"),
                    fingerprint: Some("fp-1".to_string()),
                },
                Entry::Current {
                    path: PathBuf::from("/tmp/provoli-other.pdf"),
                    fingerprint: Some("fp-2".to_string()),
                },
            ]
        );
        finish(&path);
    }

    #[test]
    fn a_re_record_refreshes_the_fingerprint() {
        let path = temp_file("refresh");
        let doc = Path::new("/tmp/provoli-a.pdf");
        add(&path, doc, Some("fp-old"));
        // A re-saved document gets a new fingerprint: the re-record
        // refreshes the entry's, and the list stays one entry.
        add(&path, doc, Some("fp-new"));
        assert_eq!(
            entries(&path),
            vec![Entry::Current {
                path: PathBuf::from("/tmp/provoli-a.pdf"),
                fingerprint: Some("fp-new".to_string()),
            }]
        );
        finish(&path);
    }

    #[test]
    fn a_legacy_list_migrates_on_the_next_write() {
        let path = temp_file("legacy");
        // The shape pre-fingerprint versions wrote (task 021).
        std::fs::write(&path, "- /tmp/provoli-a.pdf\n- /tmp/provoli-b.pdf\n")
            .expect("the legacy file writes");
        assert_eq!(
            listed(&path),
            vec!["/tmp/provoli-a.pdf", "/tmp/provoli-b.pdf"]
        );
        add(&path, Path::new("/tmp/provoli-c.pdf"), Some("fp-1"));
        // The whole list leaves in the fingerprinted shape; the legacy
        // entries carry no fingerprint of their own.
        assert_eq!(
            entries(&path),
            vec![
                Entry::Current {
                    path: PathBuf::from("/tmp/provoli-c.pdf"),
                    fingerprint: Some("fp-1".to_string()),
                },
                Entry::Current {
                    path: PathBuf::from("/tmp/provoli-a.pdf"),
                    fingerprint: None,
                },
                Entry::Current {
                    path: PathBuf::from("/tmp/provoli-b.pdf"),
                    fingerprint: None,
                },
            ]
        );
        finish(&path);
    }

    #[test]
    fn a_none_fingerprint_never_matches_another_entry() {
        let path = temp_file("none");
        // Two documents recorded without a fingerprint stay separate:
        // only a `Some` fingerprint re-keys (task 156).
        add(&path, Path::new("/tmp/provoli-a.pdf"), None);
        add(&path, Path::new("/tmp/provoli-b.pdf"), None);
        assert_eq!(
            listed(&path),
            vec!["/tmp/provoli-b.pdf", "/tmp/provoli-a.pdf"]
        );
        finish(&path);
    }
}
