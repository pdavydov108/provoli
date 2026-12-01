//! PDF processing core, separated from the UI.
//!
//! The core never references UI types; the UI calls core functions.

use std::path::Path;

pub mod bookmarks;
pub mod open;
pub mod recents;
pub mod render;
pub mod search;

/// The test fixtures directory, resolved against the crate's manifest dir.
/// Defined once so the test modules (and the app's fixture startup path)
/// don't each carry a copy of the path string.
pub(crate) fn fixtures_dir() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}
