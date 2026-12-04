//! The user's own bookmarks, persisted per document as yaml (task 068):
//! a map from file path to a list of `{ title, page }`. The PDF file
//! itself is never modified — the /Outlines tree is embedded read-only
//! metadata (see decisions.md).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use noyalib::compat::serde_yaml;

/// A user bookmark: its title and the page it points to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UserBookmark {
    /// The bookmark's title.
    pub title: String,
    /// 0-based index of the page the bookmark points to.
    pub page: usize,
}

/// The default bookmarks file: `$HOME/.config/provoli/bookmarks.yaml`.
/// With `HOME` unset (never, on a Linux desktop) the path is
/// CWD-relative.
#[allow(dead_code, reason = "tasks 069-070 (bookmarks UI) consume this")]
pub fn default_file() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/provoli/bookmarks.yaml")
}

/// The user bookmarks in `file`, keyed by the document's file path. A
/// missing file or directory returns an empty map; a corrupt or
/// unreadable file is logged and returns an empty map, too.
#[allow(dead_code, reason = "tasks 069-070 (bookmarks UI) consume this")]
pub fn load(file: &Path) -> BTreeMap<String, Vec<UserBookmark>> {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => {
            tracing::error!(%e, path = %file.display(), "failed to read bookmarks file");
            BTreeMap::new()
        }
    }
}

/// Add a bookmark to `path`'s list in `file`, in insertion order. A
/// bookmark without a title is stored as "Page {n}" (1-based). A path
/// that is not valid UTF-8 cannot be stored as a yaml key: it is
/// skipped with a logged error, `file` left untouched.
#[allow(dead_code, reason = "tasks 069-070 (bookmarks UI) consume this")]
pub fn add(file: &Path, path: &Path, title: Option<&str>, page: usize) {
    let Some(key) = path.to_str() else {
        tracing::error!(path = %path.display(), "bookmarks path is not valid UTF-8; not recorded");
        return;
    };
    let mut map = load(file);
    map.entry(key.to_string()).or_default().push(UserBookmark {
        // `page` is the 0-based index; the default title is the
        // 1-based page number.
        title: title
            .map(str::to_string)
            .unwrap_or_else(|| format!("Page {}", page + 1)),
        page,
    });
    let text = match serde_yaml::to_string(&map) {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(%e, "failed to serialize bookmarks file");
            return;
        }
    };
    write(file, &text);
}

/// Remove the bookmark at `index` from `path`'s list in `file`. An out
/// of range index is a no-op that leaves `file` untouched. When the
/// list empties, the document's key is dropped, so the file holds only
/// documents with bookmarks. A path that is not valid UTF-8 is skipped
/// with a logged error, `file` left untouched.
#[allow(dead_code, reason = "tasks 069-070 (bookmarks UI) consume this")]
pub fn remove(file: &Path, path: &Path, index: usize) {
    let Some(key) = path.to_str() else {
        tracing::error!(path = %path.display(), "bookmarks path is not valid UTF-8; not removed");
        return;
    };
    let mut map = load(file);
    let Some(list) = map.get_mut(key) else {
        return;
    };
    if index >= list.len() {
        return;
    }
    list.remove(index);
    if list.is_empty() {
        map.remove(key);
    }
    let text = match serde_yaml::to_string(&map) {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(%e, "failed to serialize bookmarks file");
            return;
        }
    };
    write(file, &text);
}

/// Change the title of the bookmark at `index` in `path`'s list in
/// `file` to `title` (task 094). An out of range index (or a document
/// without bookmarks in `file`) is a no-op that leaves `file`
/// untouched. A path that is not valid UTF-8 is skipped with a logged
/// error, `file` left untouched.
pub fn rename(file: &Path, path: &Path, index: usize, title: &str) {
    let Some(key) = path.to_str() else {
        tracing::error!(path = %path.display(), "bookmarks path is not valid UTF-8; not renamed");
        return;
    };
    let mut map = load(file);
    let Some(list) = map.get_mut(key) else {
        return;
    };
    if index >= list.len() {
        return;
    }
    list[index].title = title.to_string();
    let text = match serde_yaml::to_string(&map) {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(%e, "failed to serialize bookmarks file");
            return;
        }
    };
    write(file, &text);
}

/// Remove all of `path`'s bookmarks from `file`, dropping the
/// document's key. A document without bookmarks in `file` is a no-op
/// that leaves `file` untouched. A path that is not valid UTF-8 is
/// skipped with a logged error, `file` left untouched.
#[allow(dead_code, reason = "tasks 069-070 (bookmarks UI) consume this")]
pub fn clear(file: &Path, path: &Path) {
    let Some(key) = path.to_str() else {
        tracing::error!(path = %path.display(), "bookmarks path is not valid UTF-8; not cleared");
        return;
    };
    let mut map = load(file);
    if map.remove(key).is_none() {
        return;
    }
    let text = match serde_yaml::to_string(&map) {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(%e, "failed to serialize bookmarks file");
            return;
        }
    };
    write(file, &text);
}

/// The entries of a bookmarks file: a yaml map from document path to a
/// list of bookmarks. An empty file holds no entries; a parse error is
/// logged and yields an empty map.
fn parse(text: &str) -> BTreeMap<String, Vec<UserBookmark>> {
    let text = text.trim();
    if text.is_empty() {
        return BTreeMap::new();
    }
    match serde_yaml::from_str::<BTreeMap<String, Vec<UserBookmark>>>(text) {
        Ok(map) => map,
        Err(e) => {
            tracing::error!(%e, "failed to parse bookmarks file");
            BTreeMap::new()
        }
    }
}

/// Write `text` to `file`, creating the parent directory if needed. A
/// write error is logged.
fn write(file: &Path, text: &str) {
    let Some(parent) = file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        if let Err(e) = std::fs::write(file, text) {
            tracing::error!(%e, path = %file.display(), "failed to write bookmarks file");
        }
        return;
    };
    if let Err(e) = std::fs::create_dir_all(parent) {
        tracing::error!(%e, path = %file.display(), "failed to create bookmarks directory");
        return;
    }
    if let Err(e) = std::fs::write(file, text) {
        tracing::error!(%e, path = %file.display(), "failed to write bookmarks file");
    }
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
        add(&path, doc_a, Some("Chapter one"), 0);
        add(&path, doc_a, Some("Chapter two"), 4);
        add(&path, doc_b, None, 2);
        add(&path, doc_c, None, 0);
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
        add(&path, Path::new("/tmp/provoli-a.pdf"), None, 2);
        add(&path, Path::new("/tmp/provoli-a.pdf"), Some("Kept"), 0);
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
        add(&path, doc, Some("First"), 0);
        add(&path, doc, Some("Second"), 1);
        add(&path, doc, Some("Third"), 2);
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
        add(&path, doc, Some("First"), 0);
        add(&path, doc, Some("Second"), 1);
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
        add(&path, doc, Some("First"), 0);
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
        add(&path, Path::new("/tmp/provoli-a.pdf"), Some("First"), 0);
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
        add(&path, Path::new("/tmp/provoli-valid.pdf"), Some("First"), 0);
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
        add(&path, doc_a, Some("One"), 0);
        add(&path, doc_a, Some("Two"), 1);
        add(&path, doc_b, Some("Three"), 0);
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
        add(&path, Path::new("/tmp/provoli-recovered.pdf"), None, 0);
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
        add(&path, Path::new("/tmp/provoli-new-dir.pdf"), None, 0);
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
        add(&path, Path::new("/tmp/provoli-valid.pdf"), None, 0);
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // recorded nowhere, the existing entry untouched.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        add(&path, invalid, None, 1);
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
    fn default_file_ends_in_the_bookmarks_yaml() {
        let default = default_file();
        assert!(
            default.ends_with(".config/provoli/bookmarks.yaml"),
            "default is under $HOME: {default:?}"
        );
    }
}
