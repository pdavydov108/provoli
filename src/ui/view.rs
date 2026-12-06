//! The window's layout: the free helpers that build the
//! panes' row (`panes_row`) and the panes' containers,
//! colors, and spacing. The border with `state` is the app
//! state and its methods — `state` calls `panes_row` from
//! `App::view` (task 124).

use std::clone::Clone;
use std::rc::Rc;

use cosmic::iced::widget::container;
use cosmic::iced::widget::pane_grid;
use cosmic::iced::{Background, Color};

use super::state::{
    LeftMode, MIN_LEFT_PANE_WIDTH, PageState, Pane, SearchState, ThumbnailState, Zoom,
};
use super::{left_view, main_view};

/// Horizontal split: narrow left pane (the previews, the bookmarks, or
/// the outline, per `mode`), wider main pane, divided by the divider
/// the user can drag to resize the left pane (task 064): the drag
/// reports through `on_pane_resize`. `matches` are the active search's
/// results, highlighted in the main pane, whose top corner floats the
/// search's result counter while `search` is open (task 067).
// The pane split plus the panes' state slices, one closure per
// interactive widget; a parameter struct would hide the wiring this
// function exists to show.
#[allow(
    clippy::too_many_arguments,
    reason = "pane split, pane state slices, one closure per interactive widget"
)]
pub(in crate::ui) fn panes_row<'a, M: 'a + Clone>(
    pane_state: &'a pane_grid::State<Pane>,
    mode: LeftMode,
    thumbnails: &'a [ThumbnailState],
    bookmarks: &'a [crate::core::bookmarks::Bookmark],
    user_bookmarks: &'a [crate::core::user_bookmarks::UserBookmark],
    user_bookmark_editing: Option<usize>,
    user_bookmark_draft: &'a str,
    pages: &'a [PageState],
    matches: &'a [crate::core::search::Match],
    search: &'a SearchState,
    has_document: bool,
    zoom: f32,
    current_page: usize,
    on_left_scroll: impl Fn(f32, f32) -> M + 'a,
    on_left_click: impl Fn(usize) -> M + 'a,
    on_left_mode_select: impl Fn(LeftMode) -> M + 'a,
    on_bookmark_add: impl Fn() -> M + 'a,
    on_bookmark_remove: impl Fn(usize) -> M + 'a,
    on_bookmark_click: impl Fn(usize) -> M + 'a,
    on_bookmark_double_click: impl Fn(usize) -> M + 'a,
    on_bookmark_edit_input: impl Fn(String) -> M + 'a,
    on_bookmark_edit_submit: impl Fn() -> M + 'a,
    on_bookmark_edit_cancel: impl Fn() -> M + 'a,
    on_main_scroll: impl Fn(f32, f32) -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_pane_resize: impl Fn(pane_grid::ResizeEvent) -> M + 'a,
) -> pane_grid::PaneGrid<'a, M, cosmic::Theme, cosmic::Renderer> {
    // The grid's content builder is `Fn`, called once per pane, so each
    // pane's closures are shared — built again per pane, but the
    // closures themselves are called only to forward.
    let left_scroll = Rc::new(on_left_scroll);
    let left_click = Rc::new(on_left_click);
    let left_mode_select = Rc::new(on_left_mode_select);
    let bookmark_add = Rc::new(on_bookmark_add);
    let bookmark_remove = Rc::new(on_bookmark_remove);
    let bookmark_click = Rc::new(on_bookmark_click);
    let bookmark_double_click = Rc::new(on_bookmark_double_click);
    let bookmark_edit_input = Rc::new(on_bookmark_edit_input);
    let bookmark_edit_submit = Rc::new(on_bookmark_edit_submit);
    let bookmark_edit_cancel = Rc::new(on_bookmark_edit_cancel);
    let main_scroll = Rc::new(on_main_scroll);
    let zoom_change = Rc::new(on_zoom);

    pane_grid::PaneGrid::new(pane_state, move |_, role, _| match role {
        Pane::Left => {
            // Each closure owns its `Rc` (a per-build clone), so it can
            // outlive this builder's body: the built pane keeps it.
            let scroll = Rc::clone(&left_scroll);
            let click = Rc::clone(&left_click);
            let mode_select = Rc::clone(&left_mode_select);
            let bookmark_add = Rc::clone(&bookmark_add);
            let bookmark_remove = Rc::clone(&bookmark_remove);
            let bookmark_click = Rc::clone(&bookmark_click);
            let bookmark_double_click = Rc::clone(&bookmark_double_click);
            let bookmark_edit_input = Rc::clone(&bookmark_edit_input);
            let bookmark_edit_submit = Rc::clone(&bookmark_edit_submit);
            let bookmark_edit_cancel = Rc::clone(&bookmark_edit_cancel);
            pane_grid::Content::new(left_view::left_view(
                mode,
                thumbnails,
                bookmarks,
                user_bookmarks,
                user_bookmark_editing,
                user_bookmark_draft,
                current_page,
                move |offset, viewport_height| scroll(offset, viewport_height),
                move |page| click(page),
                move |mode| mode_select(mode),
                move || bookmark_add(),
                move |index| bookmark_remove(index),
                move |index| bookmark_click(index),
                move |index| bookmark_double_click(index),
                move |title| bookmark_edit_input(title),
                move || bookmark_edit_submit(),
                move || bookmark_edit_cancel(),
            ))
        }
        Pane::Main => {
            let scroll = Rc::clone(&main_scroll);
            let zoom_change = Rc::clone(&zoom_change);
            pane_grid::Content::new(main_view::main_view(
                pages,
                matches,
                zoom,
                search,
                has_document,
                move |offset, viewport_height| scroll(offset, viewport_height),
                move |change| zoom_change(change),
            ))
        }
    })
    .spacing(PANE_ROW_SPACING)
    .min_size(MIN_LEFT_PANE_WIDTH)
    .on_resize(PANE_DIVIDER_LEEWAY, on_pane_resize)
}

pub(crate) fn pane_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// The pane's container class (task 101): the cosmic theme styles its
/// containers through a class, not a style function, so the pane's flat
/// background wraps `pane_style` in the class's `Custom` variant.
pub(crate) fn pane_container(color: Color) -> cosmic::theme::Container<'static> {
    cosmic::theme::Container::custom(move |_theme| pane_style(color))
}

/// Background color of the side and main panes.
pub(crate) const PANE_COLOR: Color = Color::from_rgb8(0x24, 0x24, 0x24);
/// The pane's highlight fill: brighter than the pane, so a highlighted
/// element reads as a chip. Shared by the current page's number chip
/// (task 061), the active mode tab (task 069), the search's result
/// counter (task 067), and the search's engaged "Aa" toggle (task 086),
/// so the pane's highlights read consistently.
pub(crate) const HIGHLIGHT_COLOR: Color = Color::from_rgb8(0x3a, 0x3a, 0x3a);

/// The grabbable band around the pane divider, on each side (task 064): the
/// divider's hit area.
const PANE_DIVIDER_LEEWAY: f32 = 8.0;
/// The gap between the two panes (task 064), as the pane split's spacing.
const PANE_ROW_SPACING: f32 = 10.0;

/// Vertical gap between entries in the left pane's bookmark list
/// (task 098): the theme's `space_xxxs` — the density's smallest gap.
pub(crate) fn bookmark_spacing() -> f32 {
    cosmic::theme::spacing().space_xxxs as f32
}
