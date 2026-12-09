//! User interface: the application state (`state`) and the
//! window's layout helpers (`view`), re-exported here so
//! every consumer imports from `ui` as before (task 124).

mod left_view;
mod main_view;
pub(crate) mod menu_bar;
pub(crate) mod properties;
mod state;
mod view;

pub use left_view::{
    bookmark_edit_field_id, current_thumbnail_number_id, tab_button_id, tab_ink_nudge,
};
pub use menu_bar::{jump_field_id, magnifier_button_id, search_field_id};
pub use state::{
    App, EVICTION_BUFFER, LeftMode, PageState, PageStep, Pane, RENDER_BUFFER, SearchState,
    SearchStep, ThumbnailState, Zoom,
};
pub(crate) use state::{
    PAGE_SPACING, THUMBNAIL_NUMBER_GAP, THUMBNAIL_NUMBER_HEIGHT, THUMBNAIL_SCALE,
    THUMBNAIL_SPACING, parse_jump_page,
};
pub use view::panes_row;
// The four names below are read only by the crate's unit tests (app.rs,
// main_view's test module), never by production code: a plain
// `pub(crate) use` warns `unused_imports` in the non-test build, so the
// re-export exists only there.
#[cfg(test)]
pub(crate) use state::{DEFAULT_LEFT_PANE_WIDTH, DEFAULT_ZOOM, MAX_ZOOM, page_sizes};
pub(crate) use view::{
    HIGHLIGHT_COLOR, PANE_COLOR, bookmark_spacing, frost_aware, pane_container,
    pane_container_opaque,
};
