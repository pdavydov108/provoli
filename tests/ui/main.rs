//! Headless UI tests: boot the real app with a fixture PDF and drive it
//! through iced's test simulator. Task 023 covers opening a file (the
//! pages render) and the panes' scroll sync; task 024 covers the search
//! flow; task 025 covers bookmarks; task 056 covers on-demand page
//! rendering; task 057 covers the eviction of off-screen images; task
//! 058 covers the large-document acceptance; task 059 covers the main
//! pane's zoom; task 060 covers the jump-to-page field; task 061 covers
//! the page numbers under the thumbnails; task 064 covers the resizable
//! pane divider; task 085 covers the icon-only controls' tooltips; and
//! task 169 covers the text selection on the page (the model, the hit
//! test, the wrapper through the scrollable, and the copy). The
//! file menu (task 065), the recents (task 025's other half) and the
//! document-properties popup (task 066) are covered data-level in
//! `src/app.rs` instead: the cosmic menu widget and the header's
//! controls are unreachable to the simulator (task 104's re-scope).
//!
//! Task 151 split the flat test list into the per-feature modules
//! below; the shared boot harness and the cross-module helpers live
//! in `harness`.

mod harness;

mod book;
mod bookmarks;
mod jump;
mod keys;
mod open_failure;
mod panes;
mod render;
mod search;
mod selection;
mod widgets;
mod zoom;
