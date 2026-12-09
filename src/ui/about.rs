//! The About popup (task 153): a read-only panel listing the app's
//! build facts — the version, the git branch, the commit, the build
//! profile — opened from the header Help menu's "About provoli…" row.
//!
//! The panel is the same iced overlay as the document-properties
//! popup (`super::properties`): while it is open, its full-viewport
//! backdrop catches every press and reports the close. The chrome —
//! the title, the `×`, the label/value rows — is shared too, so the
//! two popups read alike.
//!
//! The facts are captured at compile time: the version and the profile
//! from cargo, the branch/commit/dirty from `build.rs`' git calls. A
//! build outside a repo (a tarball, a vendor tree) carries
//! [`UNKNOWN`] in place of the branch and commit.

use cosmic::Element;

use super::properties::{Popup, panel_chrome, popup_backdrop};

/// The fallback for a build fact the build could not capture (task
/// 153): a build outside a repo — or without git — reads it in place
/// of the branch and commit. `build.rs` emits the same string; it is
/// duplicated there because a build script is a separate crate.
const UNKNOWN: &str = "unknown";

/// The About popup: `content` wrapped so that, while `open`, the
/// build-info panel is shown above it (task 153). The same overlay
/// mechanism and close paths as the document-properties popup
/// ([`super::properties::popup`]): every press while the panel is
/// open — outside the panel, on the panel itself, a re-press on the
/// menu row — reports `on_close`.
pub fn popup<'a, M: 'a + Clone>(
    content: cosmic::Element<'a, M>,
    open: bool,
    on_close: impl Fn() -> M + 'a,
) -> cosmic::Element<'a, M> {
    let panel = open.then(|| {
        // One close message for both close paths, as the properties
        // popup builds them (task 082): the `×`'s and the backdrop's.
        popup_backdrop(
            panel_chrome(
                PANEL_TITLE,
                CLOSE_TOOLTIP,
                on_close(),
                build_info_rows(&BuildInfo::current()),
            ),
            on_close,
        )
    });
    let children = match panel {
        Some(panel) => vec![content, panel],
        None => vec![content],
    };
    Element::new(Popup::new(children))
}

/// The app's build facts, as compiled (task 153). Plain data: the
/// tests build synthetic ones; [`BuildInfo::current`] reads the real
/// ones out of the environment cargo and `build.rs` set.
struct BuildInfo {
    version: String,
    branch: String,
    commit: String,
    /// The tree carried uncommitted changes or untracked files when
    /// the binary was compiled.
    dirty: bool,
    profile: String,
}

impl BuildInfo {
    /// The facts of the binary being run, as compiled (task 153).
    fn current() -> BuildInfo {
        BuildInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            branch: env!("PROVOLI_GIT_BRANCH").to_string(),
            commit: env!("PROVOLI_GIT_COMMIT").to_string(),
            dirty: env!("PROVOLI_GIT_DIRTY") == "true",
            profile: env!("PROVOLI_PROFILE").to_string(),
        }
    }
}

/// The panel's label/value rows, in order (task 153): the version,
/// the branch, the commit — the `-dirty` suffix when the tree carried
/// uncommitted changes at compile time — and the build profile. Pure:
/// the tests drive it with synthetic facts, the fallback included.
fn build_info_rows(info: &BuildInfo) -> Vec<(String, String)> {
    let commit = or_unknown(&info.commit);
    let commit = if info.dirty {
        format!("{commit}-dirty")
    } else {
        commit
    };
    vec![
        ("Version".to_string(), or_unknown(&info.version)),
        ("Branch".to_string(), or_unknown(&info.branch)),
        ("Commit".to_string(), commit),
        ("Profile".to_string(), or_unknown(&info.profile)),
    ]
}

/// One row's value: an empty fact — a hand-built environment — reads
/// [`UNKNOWN`], so the panel never shows a blank. (`build.rs` already
/// degrades a failed git call to the fallback itself.)
fn or_unknown(value: &str) -> String {
    if value.is_empty() {
        UNKNOWN.to_string()
    } else {
        value.to_string()
    }
}

/// The panel's title (task 153): the menu row's text without the
/// ellipsis, as the properties panel's title is its row's.
const PANEL_TITLE: &str = "About provoli";
/// The close button's tooltip (task 153): mirrors the title, as the
/// properties panel's does.
const CLOSE_TOOLTIP: &str = "Close about provoli";

#[cfg(test)]
mod tests {
    use super::{BuildInfo, UNKNOWN, build_info_rows, or_unknown};

    /// Synthetic facts, the dirty flag the only variable.
    fn info(dirty: bool) -> BuildInfo {
        BuildInfo {
            version: "1.2.3".to_string(),
            branch: "cosmic-native".to_string(),
            commit: "abc1234".to_string(),
            dirty,
            profile: "debug".to_string(),
        }
    }

    /// The rows, in order (task 153).
    #[test]
    fn rows_list_the_facts_in_order() {
        assert_eq!(
            build_info_rows(&info(false)),
            vec![
                ("Version".to_string(), "1.2.3".to_string()),
                ("Branch".to_string(), "cosmic-native".to_string()),
                ("Commit".to_string(), "abc1234".to_string()),
                ("Profile".to_string(), "debug".to_string()),
            ]
        );
    }

    /// A dirty tree marks the commit (task 153): the suffix lands on
    /// the commit's value, not a row of its own.
    #[test]
    fn a_dirty_tree_marks_the_commit() {
        assert_eq!(
            build_info_rows(&info(true))[2],
            ("Commit".to_string(), "abc1234-dirty".to_string())
        );
    }

    /// An empty fact reads the fallback (task 153): the panel never
    /// shows a blank — and the dirty suffix composes onto the
    /// fallback, never onto nothing.
    #[test]
    fn empty_facts_read_unknown() {
        let blank = BuildInfo {
            version: String::new(),
            branch: String::new(),
            commit: String::new(),
            dirty: true,
            profile: String::new(),
        };
        let rows = build_info_rows(&blank);
        assert_eq!(rows[0], ("Version".to_string(), UNKNOWN.to_string()));
        assert_eq!(rows[1], ("Branch".to_string(), UNKNOWN.to_string()));
        assert_eq!(rows[2], ("Commit".to_string(), format!("{UNKNOWN}-dirty")));
        assert_eq!(rows[3], ("Profile".to_string(), UNKNOWN.to_string()));
        assert_eq!(or_unknown(""), UNKNOWN);
        assert_eq!(or_unknown("x"), "x");
    }
}
