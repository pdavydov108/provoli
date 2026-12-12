//! The app's core: pdf processing (bookmarks, open, properties,
//! render, search), the EPUB book seam (epub, task 178), the
//! rendered-page seam (pages, task 184: the format-agnostic
//! `PageSource` over the PDF path and the blitz pipeline) plus app
//! persistence (recents, state,
//! user_bookmarks, the chat's settings), the LLM seam (llm) and the
//! API key's store (secrets), separated from the UI.
//!
//! The core never references UI types; the UI calls core functions.

pub mod bookmarks;
pub mod chat;
pub mod epub;
pub mod fingerprint;
pub mod llm;
pub mod open;
pub mod pages;
pub mod properties;
pub mod recents;
pub mod render;
pub mod search;
pub mod secrets;
pub mod selection;
pub mod state;
pub mod user_bookmarks;

// The yaml file mechanics the persistence stores share (task 149):
// private to the core — the stores are its only consumers.
mod store;

/// The test fixtures directory, resolved against the crate's manifest dir.
/// Defined once so the test modules don't each carry a copy of the path
/// string.
#[cfg(test)]
pub(crate) fn fixtures_dir() -> &'static std::path::Path {
    std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures"))
}
