//! User interface: the application state (`state`) and the
//! window's layout helpers (`view`), re-exported here so
//! every consumer imports from `ui` as before (task 124).

pub(crate) mod about;
pub(crate) mod chat;
pub(crate) mod chat_settings;
mod left_view;
mod main_view;
pub(crate) mod menu_bar;
pub(crate) mod properties;
mod state;
mod view;

pub use left_view::{
    bookmark_edit_field_id, current_thumbnail_number_id, tab_button_id, tab_ink_nudge,
};
pub use main_view::context_menu_copy_id;
pub use menu_bar::{jump_field_id, magnifier_button_id, search_field_id};
// Re-export audit (task 151): a `pub` re-export needs an external
// consumer — `src/app.rs` or the `tests/ui` crate. `SearchState`
// stays `pub` because `App::search` is a pub method returning it;
// `ChatState` stays `pub` for the same reason (`App::chat`, task
// 158); `ChatPanelState` too (`App::chat_panel`, task 159);
// `EVICTION_BUFFER`/`RENDER_BUFFER` stay `pub` because
// `tests/ui/render.rs` reads them; `PageState`/`ThumbnailState` have
// no external consumer and no pub-signature exposure, so they sit
// `pub(crate)` below.
pub use state::{
    App, BookSelectDrag, BookSelectWord, ChatPanelState, ChatState, DensityRefresh,
    EVICTION_BUFFER, LeftMode, PageStep, Pane, RENDER_BUFFER, SearchState, SearchStep, Zoom,
    ZoomRefresh,
};
pub(crate) use state::{
    PAGE_SPACING, PageState, THUMBNAIL_NUMBER_GAP, THUMBNAIL_NUMBER_HEIGHT, THUMBNAIL_SPACING,
    ThumbnailState, parse_jump_page,
};
pub use view::{open_failure_banner, panes_row};
// The five names below are read only by the crate's unit tests (app.rs,
// main_view's test module), never by production code: a plain
// `pub(crate) use` warns `unused_imports` in the non-test build, so the
// re-export exists only there.
#[cfg(test)]
pub(crate) use state::{
    DEFAULT_LEFT_PANE_WIDTH, DEFAULT_ZOOM, MAX_ZOOM, THUMBNAIL_SCALE, page_sizes,
};
pub(crate) use view::{
    HIGHLIGHT_COLOR, PANE_COLOR, bookmark_spacing, frost_aware, pane_container,
    pane_container_opaque,
};
