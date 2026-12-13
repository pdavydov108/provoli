//! The user's own bookmarks, persisted per document as yaml (task 068):
//! a map from file path to the document's entry. The PDF file itself is
//! never modified — the /Outlines tree is embedded read-only metadata
//! (see decisions.md). The file handling is the shared store mechanics
//! (task 149).
//!
//! Each entry carries the document's content fingerprint (task 155) as
//! its identity, so relocating or renaming the file does not orphan the
//! bookmarks: an open whose path key is absent falls back to the
//! fingerprint and re-keys the entry (`relocate`). Entries written
//! before the fingerprint (a bare list of `{ title, page }`) still
//! read, and migrate to the fingerprinted shape on the document's next
//! write.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::store;

/// A user bookmark: its title and the page it points to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UserBookmark {
    /// The bookmark's title.
    pub title: String,
    /// 0-based index of the page the bookmark points to: a document's
    /// bare page index, or — with `chapter` set — a book chapter's
    /// local page (task 194).
    pub page: usize,
    /// The book chapter the page belongs to (task 194): `None` for a
    /// document's bare page index. `serde(default)` so bookmarks
    /// written before the field still read.
    #[serde(default)]
    pub chapter: Option<usize>,
}

/// One document's entry in the store: the fingerprinted shape (task
/// 155) or the bare list the pre-fingerprint versions wrote (task
/// 068). The legacy shape reads as an entry like any other and becomes
/// the fingerprinted one on the document's next write.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(untagged)]
enum Entry {
    /// The pre-fingerprint shape: a bare list of bookmarks.
    Legacy(Vec<UserBookmark>),
    /// The fingerprinted shape: the document's identity plus its
    /// bookmarks. A `None` fingerprint (the file could not be read at
    /// open) keeps the entry findable by path only.
    Current {
        /// The document's content fingerprint (`core::fingerprint`).
        fingerprint: Option<String>,
        /// The bookmarks, in insertion order.
        bookmarks: Vec<UserBookmark>,
    },
}

impl Entry {
    /// The entry's bookmarks, whichever shape it holds.
    fn bookmarks(self) -> Vec<UserBookmark> {
        match self {
            Entry::Legacy(list) => list,
            Entry::Current { bookmarks, .. } => bookmarks,
        }
    }

    /// How many bookmarks the entry holds, whichever shape it is.
    fn len(&self) -> usize {
        match self {
            Entry::Legacy(list) => list.len(),
            Entry::Current { bookmarks, .. } => bookmarks.len(),
        }
    }
}

/// The default bookmarks file: `$HOME/.config/provoli/bookmarks.yaml`.
/// With `HOME` unset (never, on a Linux desktop) the path is
/// CWD-relative.
pub fn default_file() -> PathBuf {
    store::default_file("bookmarks.yaml")
}

/// The user bookmarks in `file`, keyed by the document's file path. A
/// missing file or directory returns an empty map; a corrupt or
/// unreadable file is logged and returns an empty map, too. The
/// entries' fingerprints stay out: the callers work by path.
pub fn load(file: &Path) -> BTreeMap<String, Vec<UserBookmark>> {
    entries(file)
        .into_iter()
        .map(|(key, entry)| (key, entry.bookmarks()))
        .collect()
}

/// The store's raw entries: the fingerprinted shape and the legacy
/// lists alike (task 155). The read policy is the store's (task 149).
fn entries(file: &Path) -> BTreeMap<String, Entry> {
    store::read_yaml(file, "bookmarks")
}

/// The key holding this document's entry: its own when the map has
/// it, else the one whose fingerprint matches (task 155). `None`
/// when neither finds it.
fn resolve(map: &BTreeMap<String, Entry>, key: &str, fingerprint: Option<&str>) -> Option<String> {
    if map.contains_key(key) {
        return Some(key.to_owned());
    }
    let fingerprint = fingerprint?;
    map.iter()
        .find(|(_, entry)| {
            matches!(entry, Entry::Current { fingerprint: Some(f), .. } if f == fingerprint)
        })
        .map(|(found, _)| found.clone())
}

/// Move the entry whose fingerprint matches this document's to its
/// key (task 155): opening a relocated document finds the old key's
/// entry and re-keys it, so the bookmarks follow the file. A no-op
/// when the document already has its own key, when there is no
/// fingerprint to match, or when no entry carries it.
pub fn relocate(file: &Path, path: &Path, fingerprint: Option<&str>) {
    let (Some(fingerprint), Some(key)) = (fingerprint, path.to_str()) else {
        return;
    };
    let mut map = entries(file);
    if map.contains_key(key) {
        return;
    }
    let Some(old) = resolve(&map, key, Some(fingerprint)) else {
        return;
    };
    // The document's own key is absent (checked above), so the match
    // is another key's entry: moving it loses nothing.
    let Some(entry) = map.remove(&old) else {
        return;
    };
    map.insert(key.to_owned(), entry);
    store::write_yaml(file, "bookmarks", &map);
}

/// Add a bookmark to `path`'s entry in `file`, in insertion order,
/// under `fingerprint` as the entry's identity (task 155): an entry
/// that lives under another key — a relocated document whose open ran
/// without a fingerprint — follows the write to this key. A bookmark
/// without a title is stored as "Page {n}" (1-based). `chapter` names
/// the book chapter the page belongs to (task 194), `None` for a
/// document's bare page index. A path that is not valid UTF-8 cannot
/// be stored as a yaml key: it is skipped with a logged error, `file`
/// left untouched.
pub fn add(
    file: &Path,
    path: &Path,
    fingerprint: Option<&str>,
    title: Option<&str>,
    page: usize,
    chapter: Option<usize>,
) {
    let Some(key) = store::store_key(path, "bookmarks", "recorded") else {
        return;
    };
    let mut map = entries(file);
    let source = resolve(&map, key, fingerprint);
    let mut bookmarks = match source.and_then(|old| map.remove(&old)) {
        Some(Entry::Legacy(list)) => list,
        Some(Entry::Current { bookmarks, .. }) => bookmarks,
        None => Vec::new(),
    };
    bookmarks.push(UserBookmark {
        // `page` is the 0-based index; the default title is the
        // 1-based page number.
        title: title
            .map(str::to_string)
            .unwrap_or_else(|| format!("Page {}", page + 1)),
        page,
        chapter,
    });
    map.insert(
        key.to_owned(),
        Entry::Current {
            fingerprint: fingerprint.map(str::to_owned),
            bookmarks,
        },
    );
    store::write_yaml(file, "bookmarks", &map);
}

/// Remove the bookmark at `index` from `path`'s list in `file`. An out
/// of range index is a no-op that leaves `file` untouched. When the
/// list empties, the document's key is dropped, so the file holds only
/// documents with bookmarks. The write normalizes the entry's shape:
/// a legacy list leaves as the fingerprinted one (task 155). A path
/// that is not valid UTF-8 is skipped with a logged error, `file` left
/// untouched.
pub fn remove(file: &Path, path: &Path, index: usize) {
    let Some(key) = store::store_key(path, "bookmarks", "removed") else {
        return;
    };
    let mut map = entries(file);
    // The bounds first: an out of range index leaves `file` untouched.
    let Some(len) = map.get(key).map(Entry::len) else {
        return;
    };
    if index >= len {
        return;
    }
    let Some(entry) = map.remove(key) else {
        return;
    };
    // The write normalizes the entry's shape (task 155): a legacy list
    // leaves as the fingerprinted one, carrying no fingerprint of its
    // own; a Current entry's fingerprint stays with it.
    let (fingerprint, mut bookmarks) = match entry {
        Entry::Legacy(list) => (None, list),
        Entry::Current {
            fingerprint,
            bookmarks,
        } => (fingerprint, bookmarks),
    };
    bookmarks.remove(index);
    if !bookmarks.is_empty() {
        map.insert(
            key.to_owned(),
            Entry::Current {
                fingerprint,
                bookmarks,
            },
        );
    }
    store::write_yaml(file, "bookmarks", &map);
}

/// Change the title of the bookmark at `index` in `path`'s list in
/// `file` to `title` (task 094). An out of range index (or a document
/// without bookmarks in `file`) is a no-op that leaves `file`
/// untouched. The write normalizes the entry's shape: a legacy list
/// leaves as the fingerprinted one (task 155). A path that is not
/// valid UTF-8 is skipped with a logged error, `file` left untouched.
pub fn rename(file: &Path, path: &Path, index: usize, title: &str) {
    let Some(key) = store::store_key(path, "bookmarks", "renamed") else {
        return;
    };
    let mut map = entries(file);
    // The bounds first: an out of range index leaves `file` untouched.
    let Some(len) = map.get(key).map(Entry::len) else {
        return;
    };
    if index >= len {
        return;
    }
    let Some(entry) = map.remove(key) else {
        return;
    };
    // As in `remove`: the write normalizes the entry's shape (task
    // 155), the title changes, the fingerprint stays.
    let (fingerprint, mut bookmarks) = match entry {
        Entry::Legacy(list) => (None, list),
        Entry::Current {
            fingerprint,
            bookmarks,
        } => (fingerprint, bookmarks),
    };
    bookmarks[index].title = title.to_string();
    map.insert(
        key.to_owned(),
        Entry::Current {
            fingerprint,
            bookmarks,
        },
    );
    store::write_yaml(file, "bookmarks", &map);
}

/// Remove all of `path`'s bookmarks from `file`, dropping the
/// document's key. A document without bookmarks in `file` is a no-op
/// that leaves `file` untouched. A path that is not valid UTF-8 is
/// skipped with a logged error, `file` left untouched.
#[cfg(test)]
pub(crate) fn clear(file: &Path, path: &Path) {
    let Some(key) = store::store_key(path, "bookmarks", "cleared") else {
        return;
    };
    let mut map = entries(file);
    if map.remove(key).is_none() {
        return;
    }
    store::write_yaml(file, "bookmarks", &map);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bookmarks file in the system temp dir, unique to `test`, never
    /// the real `$HOME` — removed first (a leftover from a crashed run)
    /// and after the test.
    fn temp_file(test: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "provoli-bookmarks-{test}-{}.yaml",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn finish(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    fn bookmark(title: &str, page: usize) -> UserBookmark {
        UserBookmark {
            title: title.to_string(),
            page,
            chapter: None,
        }
    }

    #[test]
    fn user_bookmarks_round_trip() {
        let path = temp_file("round-trip");
        let doc_a = Path::new("/tmp/provoli-a.pdf");
        let doc_b = Path::new("/tmp/provoli-b.pdf");
        // A colon in the key: yaml may quote it; the round trip must
        // either way give back the same string.
        let doc_c = Path::new("/tmp/provoli-c:d.pdf");
        add(&path, doc_a, Some("fp-a"), Some("Chapter one"), 0, None);
        add(&path, doc_a, Some("fp-a"), Some("Chapter two"), 4, None);
        add(&path, doc_b, Some("fp-b"), None, 2, None);
        add(&path, doc_c, Some("fp-c"), None, 0, None);
        assert_eq!(
            load(&path),
            BTreeMap::from([
                (
                    "/tmp/provoli-a.pdf".to_string(),
                    vec![bookmark("Chapter one", 0), bookmark("Chapter two", 4)]
                ),
                (
                    "/tmp/provoli-b.pdf".to_string(),
                    vec![bookmark("Page 3", 2)]
                ),
                (
                    "/tmp/provoli-c:d.pdf".to_string(),
                    vec![bookmark("Page 1", 0)]
                ),
            ])
        );
        finish(&path);
    }

    #[test]
    fn add_defaults_title() {
        let path = temp_file("default-title");
        // The default title is the 1-based page number: page index 2
        // is "Page 3".
        add(
            &path,
            Path::new("/tmp/provoli-a.pdf"),
            Some("fp-a"),
            None,
            2,
            None,
        );
        add(
            &path,
            Path::new("/tmp/provoli-a.pdf"),
            Some("fp-a"),
            Some("Kept"),
            0,
            None,
        );
        assert_eq!(
            load(&path)
                .into_iter()
                .next()
                .expect("the document's entry"),
            (
                "/tmp/provoli-a.pdf".to_string(),
                vec![bookmark("Page 3", 2), bookmark("Kept", 0)]
            )
        );
        finish(&path);
    }

    #[test]
    fn remove_by_index() {
        let path = temp_file("remove");
        let doc = Path::new("/tmp/provoli-a.pdf");
        add(&path, doc, Some("fp-a"), Some("First"), 0, None);
        add(&path, doc, Some("fp-a"), Some("Second"), 1, None);
        add(&path, doc, Some("fp-a"), Some("Third"), 2, None);
        remove(&path, doc, 1);
        assert_eq!(
            load(&path)
                .into_iter()
                .next()
                .expect("the document's entry"),
            (
                "/tmp/provoli-a.pdf".to_string(),
                vec![bookmark("First", 0), bookmark("Third", 2)]
            )
        );
        // An out of range index is a no-op.
        remove(&path, doc, 9);
        assert_eq!(
            load(&path)
                .get("/tmp/provoli-a.pdf")
                .expect("the document's entry"),
            &[bookmark("First", 0), bookmark("Third", 2)]
        );
        // Removing the last bookmark drops the document's key.
        remove(&path, doc, 0);
        remove(&path, doc, 0);
        assert!(load(&path).is_empty());
        finish(&path);
    }

    #[test]
    fn rename_updates_the_title() {
        let path = temp_file("rename");
        let doc = Path::new("/tmp/provoli-a.pdf");
        add(&path, doc, Some("fp-a"), Some("First"), 0, None);
        add(&path, doc, Some("fp-a"), Some("Second"), 1, None);
        rename(&path, doc, 0, "Renamed");
        // The renamed entry's title changes; its page, and the other
        // entry, are untouched.
        assert_eq!(
            load(&path)
                .get("/tmp/provoli-a.pdf")
                .expect("the document's entry"),
            &[bookmark("Renamed", 0), bookmark("Second", 1)]
        );
        finish(&path);
    }

    #[test]
    fn rename_out_of_range_leaves_the_file_untouched() {
        let path = temp_file("rename-out-of-range");
        let doc = Path::new("/tmp/provoli-a.pdf");
        add(&path, doc, Some("fp-a"), Some("First"), 0, None);
        let before = std::fs::read(&path).expect("the file reads");
        rename(&path, doc, 9, "Renamed");
        assert_eq!(
            std::fs::read(&path).expect("the file reads"),
            before,
            "an out of range index is a no-op"
        );
        finish(&path);
    }

    #[test]
    fn rename_missing_document_leaves_the_file_untouched() {
        let path = temp_file("rename-missing-doc");
        add(
            &path,
            Path::new("/tmp/provoli-a.pdf"),
            Some("fp-a"),
            Some("First"),
            0,
            None,
        );
        let before = std::fs::read(&path).expect("the file reads");
        rename(&path, Path::new("/tmp/provoli-none.pdf"), 0, "Renamed");
        assert_eq!(
            std::fs::read(&path).expect("the file reads"),
            before,
            "a document without bookmarks is a no-op"
        );
        finish(&path);
    }

    #[test]
    fn rename_skips_non_utf8_path() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = temp_file("rename-non-utf8");
        add(
            &path,
            Path::new("/tmp/provoli-valid.pdf"),
            Some("fp-valid"),
            Some("First"),
            0,
            None,
        );
        let before = std::fs::read(&path).expect("the file reads");
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // renamed nowhere, the existing entry untouched.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        rename(&path, invalid, 0, "Renamed");
        assert_eq!(
            std::fs::read(&path).expect("the file reads"),
            before,
            "a non-UTF-8 path is a no-op"
        );
        finish(&path);
    }

    #[test]
    fn clear_drops_the_document() {
        let path = temp_file("clear");
        let doc_a = Path::new("/tmp/provoli-a.pdf");
        let doc_b = Path::new("/tmp/provoli-b.pdf");
        add(&path, doc_a, Some("fp-a"), Some("One"), 0, None);
        add(&path, doc_a, Some("fp-a"), Some("Two"), 1, None);
        add(&path, doc_b, Some("fp-b"), Some("Three"), 0, None);
        clear(&path, doc_a);
        assert_eq!(
            load(&path),
            BTreeMap::from([("/tmp/provoli-b.pdf".to_string(), vec![bookmark("Three", 0)])])
        );
        // A document without bookmarks is a no-op.
        clear(&path, Path::new("/tmp/provoli-none.pdf"));
        assert_eq!(
            load(&path),
            BTreeMap::from([("/tmp/provoli-b.pdf".to_string(), vec![bookmark("Three", 0)])])
        );
        finish(&path);
    }

    #[test]
    fn user_bookmarks_corrupt() {
        let path = temp_file("corrupt");
        std::fs::write(&path, b"not: [a valid bookmarks file").expect("corrupt file writes");
        assert!(load(&path).is_empty());
        // A later add recovers: the map now holds just the new entry.
        add(
            &path,
            Path::new("/tmp/provoli-recovered.pdf"),
            Some("fp-recovered"),
            None,
            0,
            None,
        );
        assert_eq!(
            load(&path),
            BTreeMap::from([(
                "/tmp/provoli-recovered.pdf".to_string(),
                vec![bookmark("Page 1", 0)]
            )])
        );
        finish(&path);
    }

    #[test]
    fn user_bookmarks_missing_dir() {
        // Neither the file nor its parent directory exists.
        let path = std::env::temp_dir().join(format!(
            "provoli-bookmarks-missing-{}-no-such-dir/bookmarks.yaml",
            std::process::id()
        ));
        assert!(load(&path).is_empty());
    }

    #[test]
    fn user_bookmarks_empty_file() {
        let path = temp_file("empty");
        std::fs::write(&path, b"").expect("empty file writes");
        assert!(load(&path).is_empty());
        finish(&path);
    }

    #[test]
    fn add_creates_the_parent_directory() {
        let path = std::env::temp_dir().join(format!(
            "provoli-bookmarks-dir-{}-new-dir/bookmarks.yaml",
            std::process::id()
        ));
        add(
            &path,
            Path::new("/tmp/provoli-new-dir.pdf"),
            Some("fp-new-dir"),
            None,
            0,
            None,
        );
        assert_eq!(
            load(&path),
            BTreeMap::from([(
                "/tmp/provoli-new-dir.pdf".to_string(),
                vec![bookmark("Page 1", 0)]
            )])
        );
        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[test]
    fn add_skips_non_utf8_path() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = temp_file("non-utf8");
        add(
            &path,
            Path::new("/tmp/provoli-valid.pdf"),
            Some("fp-valid"),
            None,
            0,
            None,
        );
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // recorded nowhere, the existing entry untouched.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        add(&path, invalid, Some("fp-invalid"), None, 1, None);
        assert_eq!(
            load(&path),
            BTreeMap::from([(
                "/tmp/provoli-valid.pdf".to_string(),
                vec![bookmark("Page 1", 0)]
            )])
        );
        finish(&path);
    }

    #[test]
    fn add_records_the_fingerprint() {
        let path = temp_file("fingerprint");
        let doc = Path::new("/tmp/provoli-a.pdf");
        add(&path, doc, Some("fp-1"), Some("First"), 0, None);
        assert_eq!(
            entries(&path),
            BTreeMap::from([(
                "/tmp/provoli-a.pdf".to_string(),
                Entry::Current {
                    fingerprint: Some("fp-1".to_string()),
                    bookmarks: vec![bookmark("First", 0)],
                }
            )])
        );
        // The flattened view is unchanged by the fingerprint.
        assert_eq!(
            load(&path).get("/tmp/provoli-a.pdf"),
            Some(&vec![bookmark("First", 0)])
        );
        finish(&path);
    }

    #[test]
    fn relocate_moves_a_relocated_document_s_entry() {
        let path = temp_file("relocate");
        let old = Path::new("/tmp/provoli-a.pdf");
        let new = Path::new("/tmp/provoli-b.pdf");
        add(&path, old, Some("fp-1"), Some("First"), 0, None);
        add(&path, old, Some("fp-1"), Some("Second"), 2, None);
        relocate(&path, new, Some("fp-1"));
        // The entry follows the document: the new key holds it, the
        // old key is gone, the fingerprint rides along.
        assert_eq!(
            load(&path),
            BTreeMap::from([(
                "/tmp/provoli-b.pdf".to_string(),
                vec![bookmark("First", 0), bookmark("Second", 2)]
            )])
        );
        assert_eq!(
            entries(&path),
            BTreeMap::from([(
                "/tmp/provoli-b.pdf".to_string(),
                Entry::Current {
                    fingerprint: Some("fp-1".to_string()),
                    bookmarks: vec![bookmark("First", 0), bookmark("Second", 2)],
                }
            )])
        );
        // A later write under the new key keeps the entry as one.
        add(&path, new, Some("fp-1"), Some("Third"), 4, None);
        assert_eq!(
            load(&path).get("/tmp/provoli-b.pdf"),
            Some(&vec![
                bookmark("First", 0),
                bookmark("Second", 2),
                bookmark("Third", 4)
            ])
        );
        finish(&path);
    }

    #[test]
    fn relocate_is_a_noop_without_a_match() {
        let path = temp_file("relocate-noop");
        let old = Path::new("/tmp/provoli-a.pdf");
        add(&path, old, Some("fp-1"), Some("First"), 0, None);
        let before = std::fs::read(&path).expect("the file reads");
        // No fingerprint to match: nothing moves.
        relocate(&path, Path::new("/tmp/provoli-b.pdf"), None);
        assert_eq!(std::fs::read(&path).expect("the file reads"), before);
        // A fingerprint no entry carries: nothing moves.
        relocate(&path, Path::new("/tmp/provoli-b.pdf"), Some("fp-2"));
        assert_eq!(std::fs::read(&path).expect("the file reads"), before);
        // The document's own key exists: even a matching fingerprint
        // leaves the entry where it is.
        relocate(&path, old, Some("fp-1"));
        assert_eq!(std::fs::read(&path).expect("the file reads"), before);
        finish(&path);
    }

    #[test]
    fn a_legacy_list_migrates_on_the_next_write() {
        let path = temp_file("legacy");
        // The shape pre-fingerprint versions wrote (task 068).
        std::fs::write(&path, "/tmp/provoli-a.pdf:\n  - title: Old\n    page: 0\n")
            .expect("the legacy file writes");
        assert_eq!(
            load(&path),
            BTreeMap::from([("/tmp/provoli-a.pdf".to_string(), vec![bookmark("Old", 0)])])
        );
        add(
            &path,
            Path::new("/tmp/provoli-a.pdf"),
            Some("fp-1"),
            None,
            1,
            None,
        );
        // The entry is now fingerprinted, and the legacy bookmark
        // survived the migration.
        assert_eq!(
            entries(&path),
            BTreeMap::from([(
                "/tmp/provoli-a.pdf".to_string(),
                Entry::Current {
                    fingerprint: Some("fp-1".to_string()),
                    bookmarks: vec![bookmark("Old", 0), bookmark("Page 2", 1)],
                }
            )])
        );
        finish(&path);
    }

    #[test]
    fn remove_and_rename_normalize_a_legacy_entry() {
        let path = temp_file("legacy-normalize");
        let doc = Path::new("/tmp/provoli-a.pdf");
        std::fs::write(
            &path,
            "/tmp/provoli-a.pdf:\n  - title: First\n    page: 0\n  - title: Second\n    page: 1\n",
        )
        .expect("the legacy file writes");
        // Any write migrates the shape, not just `add` (task 155).
        remove(&path, doc, 0);
        assert_eq!(
            entries(&path),
            BTreeMap::from([(
                "/tmp/provoli-a.pdf".to_string(),
                Entry::Current {
                    fingerprint: None,
                    bookmarks: vec![bookmark("Second", 1)],
                }
            )])
        );
        rename(&path, doc, 0, "Renamed");
        assert_eq!(
            entries(&path),
            BTreeMap::from([(
                "/tmp/provoli-a.pdf".to_string(),
                Entry::Current {
                    fingerprint: None,
                    bookmarks: vec![bookmark("Renamed", 1)],
                }
            )])
        );
        finish(&path);
    }

    #[test]
    fn an_entry_without_a_fingerprint_stays_path_findable() {
        let path = temp_file("no-fingerprint");
        let old = Path::new("/tmp/provoli-a.pdf");
        add(&path, old, None, Some("First"), 0, None);
        // A relocation cannot match an entry that carries no
        // fingerprint: it stays under its path, as before task 155.
        relocate(&path, Path::new("/tmp/provoli-b.pdf"), Some("fp-1"));
        assert_eq!(
            load(&path),
            BTreeMap::from([("/tmp/provoli-a.pdf".to_string(), vec![bookmark("First", 0)])])
        );
        finish(&path);
    }

    #[test]
    fn default_file_ends_in_the_bookmarks_yaml() {
        let default = default_file();
        assert!(
            default.ends_with(".config/provoli/bookmarks.yaml"),
            "default is under $HOME: {default:?}"
        );
    }
}
