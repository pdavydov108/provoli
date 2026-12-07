//! The app's layout state, persisted as yaml (task 062): the global
//! window layout plus a per-document layout (left-pane width, zoom),
//! stored beside the recents.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use noyalib::compat::serde_yaml;

/// The global window layout: its pixel size and its top-left position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WindowLayout {
    /// The window's (width, height) in pixels.
    pub size: (u32, u32),
    /// The window's top-left (x, y) in pixels.
    pub position: (i32, i32),
}

/// The per-document layout: the left pane's width, its visibility
/// (task 128), and the main pane's zoom.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DocLayout {
    /// The left pane's width in pixels.
    pub left_width: f32,
    /// The main pane's zoom scale.
    pub zoom: f32,
    /// Whether the left pane is visible (task 128): files written before
    /// the field existed carry no entry, which this default loads as
    /// visible.
    #[serde(default = "default_true")]
    pub left_visible: bool,
}

/// The serde default for `DocLayout`'s `left_visible` (task 128): a
/// layout file predating the field opens with the pane visible.
fn default_true() -> bool {
    true
}

/// The app's layout state: the global window layout and a per-document
/// layout, keyed by the document's file path (a UTF-8 string).
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct WindowState {
    /// The window's layout.
    pub window: WindowLayout,
    /// Each open document's layout, keyed by file path.
    pub documents: BTreeMap<String, DocLayout>,
}

impl Default for WindowLayout {
    fn default() -> Self {
        Self {
            size: (1280, 720),
            position: (0, 0),
        }
    }
}

impl Default for DocLayout {
    fn default() -> Self {
        Self {
            // The app's default left-pane width (task 064): the value a
            // document without a stored layout opens at.
            left_width: 160.0,
            zoom: 2.0,
            // The pane is visible by default (task 128): a document
            // without a stored layout opens with it shown.
            left_visible: true,
        }
    }
}

/// The default state file: `$HOME/.config/provoli/state.yaml`. With
/// `HOME` unset (never, on a Linux desktop) the path is CWD-relative.
pub fn default_file() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/provoli/state.yaml")
}

/// The layout state in `file`. A missing file or directory returns the
/// default state; a corrupt or unreadable file is logged and returns the
/// default state, too.
pub fn load(file: &Path) -> WindowState {
    match std::fs::read_to_string(file) {
        Ok(text) => parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => WindowState::default(),
        Err(e) => {
            tracing::error!(%e, path = %file.display(), "failed to read state file");
            WindowState::default()
        }
    }
}

/// Write `state` to `file`, creating the parent directory if needed. A
/// serialization or write error is logged; `file` is left as it was.
pub fn save(file: &Path, state: &WindowState) {
    let text = match serde_yaml::to_string(state) {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(%e, "failed to serialize state file");
            return;
        }
    };
    write(file, &text);
}

/// Record `layout` for the document at `path` in `file`: the state is
/// loaded, the document's entry set (replacing any previous one), and
/// the state saved. A path that is not valid UTF-8 cannot be stored as a
/// yaml key: it is skipped with a logged error, `file` left untouched.
#[cfg(test)]
pub(crate) fn set_document(file: &Path, path: &Path, layout: DocLayout) {
    let Some(key) = path.to_str() else {
        tracing::error!(path = %path.display(), "state document path is not valid UTF-8; not recorded");
        return;
    };
    let mut state = load(file);
    state.documents.insert(key.to_owned(), layout);
    save(file, &state);
}

/// The state of a state file: the window layout and the per-document
/// entries. An empty file holds the default state; a parse error is
/// logged and yields the default state.
fn parse(text: &str) -> WindowState {
    let text = text.trim();
    if text.is_empty() {
        return WindowState::default();
    }
    match serde_yaml::from_str::<WindowState>(text) {
        Ok(state) => state,
        Err(e) => {
            tracing::error!(%e, "failed to parse state file");
            WindowState::default()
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
            tracing::error!(%e, path = %file.display(), "failed to write state file");
        }
        return;
    };
    if let Err(e) = std::fs::create_dir_all(parent) {
        tracing::error!(%e, path = %file.display(), "failed to create state directory");
        return;
    }
    if let Err(e) = std::fs::write(file, text) {
        tracing::error!(%e, path = %file.display(), "failed to write state file");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A state file in the system temp dir, unique to `test`, never the
    /// real `$HOME` — removed first (a leftover from a crashed run) and
    /// after the test.
    fn temp_file(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("provoli-state-{test}-{}.yaml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn finish(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    /// A state with a window and two documents, for round-trip comparison.
    fn sample() -> WindowState {
        WindowState {
            window: WindowLayout {
                size: (1024, 768),
                position: (12, 34),
            },
            documents: BTreeMap::from([
                (
                    "/tmp/provoli-a.pdf".to_owned(),
                    DocLayout {
                        left_width: 280.0,
                        zoom: 2.25,
                        left_visible: true,
                    },
                ),
                (
                    "/tmp/provoli-b.pdf".to_owned(),
                    DocLayout {
                        left_width: 320.0,
                        zoom: 1.0,
                        left_visible: false,
                    },
                ),
            ]),
        }
    }

    #[test]
    fn state_round_trip() {
        let path = temp_file("round-trip");
        let state = sample();
        save(&path, &state);
        assert_eq!(load(&path), state, "load after save is the identity");
        finish(&path);
    }

    #[test]
    fn state_corrupt() {
        let path = temp_file("corrupt");
        std::fs::write(&path, b"not: [a valid state file").expect("corrupt file writes");
        // A corrupt file loads as the default state, never panicking.
        assert_eq!(load(&path), WindowState::default());
        // A later save recovers: the file now holds the saved state.
        let state = sample();
        save(&path, &state);
        assert_eq!(load(&path), state);
        finish(&path);
    }

    #[test]
    fn state_legacy_file_loads_the_pane_visible() {
        // A layout file written before `left_visible` existed (task
        // 128) carries no entry for it: the serde default loads the
        // pane as visible, and the other fields land as written.
        let path = temp_file("legacy");
        let text = "window:\n  size: [1024, 768]\n  position: [12, 34]\ndocuments:\n  \"/tmp/provoli-a.pdf\":\n    left_width: 280.0\n    zoom: 2.25\n";
        std::fs::write(&path, text).expect("legacy file writes");
        let state = load(&path);
        assert_eq!(
            state.documents.get("/tmp/provoli-a.pdf"),
            Some(&DocLayout {
                left_width: 280.0,
                zoom: 2.25,
                left_visible: true,
            }),
            "the missing field defaults to visible"
        );
        // A hidden entry, written with the field, still loads hidden.
        std::fs::write(
            &path,
            text.replace("zoom: 2.25", "zoom: 2.25\n    left_visible: false"),
        )
        .expect("hidden file writes");
        assert_eq!(
            load(&path)
                .documents
                .get("/tmp/provoli-a.pdf")
                .map(|layout| layout.left_visible),
            Some(false),
            "an explicit false is kept"
        );
        finish(&path);
    }

    #[test]
    fn state_missing_file() {
        // Neither the file nor its parent directory exists.
        let path = std::env::temp_dir().join(format!(
            "provoli-state-missing-{}-no-such-dir/state.yaml",
            std::process::id()
        ));
        assert_eq!(load(&path), WindowState::default());
    }

    #[test]
    fn state_empty_file() {
        let path = temp_file("empty");
        std::fs::write(&path, b"").expect("empty file writes");
        assert_eq!(load(&path), WindowState::default());
        finish(&path);
    }

    #[test]
    fn state_save_creates_dir() {
        let path = std::env::temp_dir().join(format!(
            "provoli-state-dir-{}-new-dir/state.yaml",
            std::process::id()
        ));
        let state = sample();
        save(&path, &state);
        assert_eq!(load(&path), state);
        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[test]
    fn state_set_document() {
        let path = temp_file("set-document");
        set_document(
            &path,
            Path::new("/tmp/provoli-a.pdf"),
            DocLayout {
                left_width: 260.0,
                zoom: 1.5,
                left_visible: true,
            },
        );
        let state = load(&path);
        assert_eq!(
            state.documents.get("/tmp/provoli-a.pdf"),
            Some(&DocLayout {
                left_width: 260.0,
                zoom: 1.5,
                left_visible: true,
            })
        );
        // Setting the same document again replaces its entry (an
        // insert-if-absent would leave the first layout in place).
        set_document(
            &path,
            Path::new("/tmp/provoli-a.pdf"),
            DocLayout {
                left_width: 300.0,
                zoom: 2.0,
                left_visible: false,
            },
        );
        let state = load(&path);
        assert_eq!(state.documents.len(), 1, "no duplicate key");
        assert_eq!(
            state.documents.get("/tmp/provoli-a.pdf"),
            Some(&DocLayout {
                left_width: 300.0,
                zoom: 2.0,
                left_visible: false,
            }),
            "the second layout replaced the first"
        );
        finish(&path);
    }

    #[test]
    fn state_set_document_non_utf8_path_is_skipped() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let path = temp_file("non-utf8");
        set_document(
            &path,
            Path::new("/tmp/provoli-valid.pdf"),
            DocLayout::default(),
        );
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // recorded nowhere, the existing entry untouched.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        set_document(&path, invalid, DocLayout::default());
        assert_eq!(
            load(&path).documents.len(),
            1,
            "the invalid path is skipped"
        );
        assert!(load(&path).documents.contains_key("/tmp/provoli-valid.pdf"));
        finish(&path);
    }

    #[test]
    fn state_default_file() {
        let default = default_file();
        assert!(
            default.ends_with(".config/provoli/state.yaml"),
            "default is under $HOME: {default:?}"
        );
    }
}
