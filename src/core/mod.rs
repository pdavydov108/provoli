//! PDF processing core, separated from the UI.
//!
//! The core never references UI types; the UI calls core functions.

pub mod open;
pub mod render;
pub mod search;
