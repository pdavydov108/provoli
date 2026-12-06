//! The app's core: pdf processing (bookmarks, open, properties,
//! render, search) plus app persistence (recents, state,
//! user_bookmarks), separated from the UI.
//!
//! The core never references UI types; the UI calls core functions.

pub mod bookmarks;
pub mod open;
pub mod properties;
pub mod recents;
pub mod render;
pub mod search;
pub mod state;
pub mod user_bookmarks;

/// The test fixtures directory, resolved against the crate's manifest dir.
/// Defined once so the test modules don't each carry a copy of the path
/// string.
#[cfg(test)]
pub(crate) fn fixtures_dir() -> &'static std::path::Path {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}
