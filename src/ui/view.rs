//! The window's layout: the free helpers that build the
//! panes' row (`panes_row`) and the panes' containers,
//! colors, and spacing. The border with `state` is the app
//! state: `panes_row` reads an `App`'s view data and builds the
//! layout, and `state` defines none of these helpers (task 124;
//! task 150 folded the `App::view` pass-through in here).

use std::clone::Clone;
use std::rc::Rc;

use cosmic::iced::widget::pane_grid;
use cosmic::iced::widget::{Column, Row, button, column, container, row, text};
use cosmic::iced::{Background, Color, Length, Point};
use cosmic::widget::tooltip;

use super::state::{App, LeftMode, MIN_LEFT_PANE_WIDTH, Pane, Zoom};
use super::{left_view, main_view};

/// The window's full layout (task 102): the left and main panes in
/// their draggable split (task 064) — the whole body below the COSMIC
/// header (the File menu in its start region, the search and the jump
/// field in its end region, built by the `Application` impl's
/// `header_start`/`header_end`, so no top-row closures reach the
/// body). Horizontal split: narrow left pane (the previews, the
/// bookmarks, or the outline, per the app's mode), wider main pane,
/// divided by the divider the user can drag to resize the left pane:
/// the drag reports through `on_pane_resize`. The app's active
/// search's matches are highlighted in the main pane, whose top
/// corner floats the search's result counter while the search is open
/// (task 067). The returned column fills its container.
/// `on_left_scroll` and `on_main_scroll` report a pane's scroll
/// offset in pixels from the top of its content and the pane's
/// viewport height — a user scroll or the pane's own report when its
/// content or bounds change;
/// `on_pane_resize` reports the pane divider's drag — the split's new
/// ratio, as the grid reports it (task 064);
/// `on_left_click` reports the page index of a clicked thumbnail, or
/// the page a clicked outline or user-bookmark row points to;
/// `on_chapter_click` reports the index of a clicked chapter row of the
/// open book's table of contents (task 179);
/// `on_left_mode_select` reports the left pane's pressed mode tab
/// (task 069);
/// `on_bookmark_add` and `on_bookmark_remove` report the Bookmarks
/// mode's add button, and the index of the pressed row's × (task
/// 070);
/// `on_bookmark_click` reports the index of a pressed user-bookmark
/// row (a single press: navigate to the row's page), and
/// `on_bookmark_double_click` the row's index double-pressed — the
/// fork's native double-click (task 122): the row's title starts
/// editing, focused;
/// `on_zoom` reports the main pane's zoom changes — Ctrl+wheel over
/// the main pane (the header menu's zoom rows, task 099, publish the
/// header's own action instead);
/// `on_selection_press`, `on_selection_drag`, and `on_selection_word`
/// report the main pane's selection wrapper's press, drag, and
/// double-press over the pages (tasks 169 and 170) — the page under
/// the cursor (`None` off every page) and the point in the page's pixel
/// space; `on_context_menu` reports the wrapper's right-press for the
/// selection's context menu (task 172) — the same report plus the
/// cursor's content-space position, where the menu opens — and
/// `on_context_menu_close` the menu's close.
// The app's view data plus one closure per interactive widget; a
// parameter struct would hide the wiring this function exists to
// show.
#[allow(
    clippy::too_many_arguments,
    reason = "the app's view data, one closure per interactive widget"
)]
pub fn panes_row<'a, M: 'a + Clone>(
    app: &'a App,
    on_left_scroll: impl Fn(f32, f32) -> M + 'a,
    on_left_click: impl Fn(usize) -> M + 'a,
    on_chapter_click: impl Fn(usize) -> M + 'a,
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
    on_selection_press: impl Fn(Option<usize>, Point) -> M + 'a,
    on_selection_drag: impl Fn(Option<usize>, Point) -> M + 'a,
    on_selection_word: impl Fn(Option<usize>, Point) -> M + 'a,
    on_context_menu: impl Fn(Option<usize>, Point, Point) -> M + 'a,
    on_context_menu_close: impl Fn() -> M + 'a,
    on_pane_resize: impl Fn(pane_grid::ResizeEvent) -> M + 'a,
) -> Column<'a, M, cosmic::Theme, cosmic::Renderer> {
    // The view data, read off the app once (task 150: the old
    // `App::view` pass-through carried these as parameters).
    let mode = app.left_mode();
    let thumbnails = app.thumbnails();
    let bookmarks = app.bookmarks();
    let user_bookmarks = app.user_bookmarks();
    let user_bookmark_editing = app.editing_bookmark();
    let user_bookmark_draft = app.bookmark_draft();
    let pages = app.pages();
    let book = app.book();
    let matches = app.search().matches();
    let selection = app.selection();
    let context_menu = app.context_menu();
    let search = app.search();
    let has_document = app.has_document();
    let has_book = app.has_book();
    // A book's search (task 206): the matches mapped onto the run's
    // slots — the overlay draws them on the run's pages like a
    // document's — and the current match's index in that mapped list,
    // computed per build, the run changing often enough that the
    // mapping is not stored. Empty for a document's search, which the
    // list above carries.
    let (book_matches, book_current) = if has_book {
        app.book_search_view()
    } else {
        (Vec::new(), None)
    };
    let matches = if has_book {
        book_matches.as_slice()
    } else {
        matches
    };
    // The current match's index in the list above (task 211): the
    // overlay draws that match's box apart. The book's names an entry
    // of the mapped list — `None` when the current match's chapter is
    // beyond the run, where the mapping drops it; the document's
    // indexes its own list.
    let current = if has_book {
        book_current
    } else {
        search.current_index()
    };
    // The book's drag selection (task 207): the slices mapped onto the
    // run's slots — the highlight overlay's seam, the mapping the
    // state rebuilds at every site that moves the slices or the run's
    // slot order. While a book is open it replaces the document's
    // selection; the two never overlap (a book swap resets both).
    let selection = if has_book {
        app.book_selection_view()
    } else {
        selection
    };
    let zoom = app.zoom();
    let current_page = app.current_page();
    // The grid's content builder is `Fn`, called once per pane, so each
    // pane's closures are shared — built again per pane, but the
    // closures themselves are called only to forward.
    let left_scroll = Rc::new(on_left_scroll);
    let left_click = Rc::new(on_left_click);
    let chapter_click = Rc::new(on_chapter_click);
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
    let selection_press = Rc::new(on_selection_press);
    let selection_drag = Rc::new(on_selection_drag);
    let selection_word = Rc::new(on_selection_word);
    let context_menu_press = Rc::new(on_context_menu);
    let context_menu_close = Rc::new(on_context_menu_close);
    // The chapter rows' tooltip threshold scales with the pane's
    // rendered width (task 192), so the view reads it once per build.
    let left_pane_width = app.left_pane_width();

    column![
        pane_grid::PaneGrid::new(app.pane_state(), move |_, role, _| match role {
            Pane::Left => {
                // Each closure owns its `Rc` (a per-build clone), so it can
                // outlive this builder's body: the built pane keeps it.
                let scroll = Rc::clone(&left_scroll);
                let click = Rc::clone(&left_click);
                let chapter_click = Rc::clone(&chapter_click);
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
                    book,
                    left_pane_width,
                    // The tab row starts showing once a file opens
                    // (task 195).
                    has_document || has_book,
                    move |offset, viewport_height| scroll(offset, viewport_height),
                    move |page| click(page),
                    move |chapter| chapter_click(chapter),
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
                let selection_press = Rc::clone(&selection_press);
                let selection_drag = Rc::clone(&selection_drag);
                let selection_word = Rc::clone(&selection_word);
                let context_menu_press = Rc::clone(&context_menu_press);
                let context_menu_close = Rc::clone(&context_menu_close);
                pane_grid::Content::new(main_view::main_view(
                    pages,
                    matches,
                    current,
                    selection,
                    zoom,
                    search,
                    has_document,
                    has_book,
                    context_menu,
                    move |offset, viewport_height| scroll(offset, viewport_height),
                    move |change| zoom_change(change),
                    move |page, point| selection_press(page, point),
                    move |page, point| selection_drag(page, point),
                    move |page, point| selection_word(page, point),
                    move |page, point, at| context_menu_press(page, point, at),
                    move || context_menu_close(),
                ))
            }
        })
        .spacing(PANE_ROW_SPACING)
        .min_size(MIN_LEFT_PANE_WIDTH)
        .on_resize(PANE_DIVIDER_LEEWAY, on_pane_resize)
    ]
    .width(Length::Fill)
    .height(Length::Fill)
}

pub(crate) fn pane_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// The pane's container class (task 101): the cosmic theme styles its
/// containers through a class, not a style function, so the pane's flat
/// background wraps `pane_style` in the class's `Custom` variant. The
/// fill is frost-aware (task 127): while the theme's frost is on, the
/// surface draws at the theme's frost alpha, so the compositor's blur
/// shows through it.
pub(crate) fn pane_container(color: Color) -> cosmic::theme::Container<'static> {
    cosmic::theme::Container::custom(move |theme| pane_style(frost_aware(theme, color)))
}

/// The pane's container class, opaque no matter the theme's frost
/// (task 127): for the content stand-ins — the pending page and
/// thumbnail placeholders — which stand in for the (opaque) page and
/// thumbnail, so the compositor's blur must not show through them.
pub(crate) fn pane_container_opaque(color: Color) -> cosmic::theme::Container<'static> {
    cosmic::theme::Container::custom(move |_theme| pane_style(color))
}

/// A hand-rolled surface color under the given theme (task 127): while
/// the theme's frost is on, the color's alpha becomes the theme's frost
/// alpha — the same alpha the theme puts on its own frosted backgrounds
/// (`cosmic.background(true).base`, derived from the theme's
/// `alpha_map`) — so the compositor's blur shows through the surface;
/// the hue stays, the palette is ours. While the frost is off the color
/// is untouched, so the frost-off rendering is byte-identical to
/// before. The class closures receive the live theme, so a runtime
/// frost flip re-styles the surfaces without any app-side caching.
pub(crate) fn frost_aware(theme: &cosmic::theme::Theme, color: Color) -> Color {
    if theme.transparent {
        // The fork's `Color` has no `with_alpha`: a struct update keeps
        // the hue, replaces the alpha.
        Color {
            a: theme.cosmic().background(true).base.alpha,
            ..color
        }
    } else {
        color
    }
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

/// The open-failure banner (task 188): the dismissible notice row
/// over the panes — the failed open's message, naming the path and
/// the error, with the × that dismisses it. The owner's report of
/// 2026-12-13: a moved file's recents entry, nothing happening — the
/// notice is the feedback. Non-modal: the row sits above the body
/// and never covers the document, and the app stays usable
/// underneath. `None` — no open has failed — builds the empty row
/// the body's column carries as a placeholder, so the column's shape
/// stays stable as the banner appears and goes (like the body's
/// always-present Stack, task 167): the reading position survives
/// the notice.
pub fn open_failure_banner<'a, M: 'a + Clone>(
    failure: Option<&'a str>,
    on_dismiss: impl Fn() -> M + 'a,
) -> Row<'a, M, cosmic::Theme, cosmic::Renderer> {
    let Some(failure) = failure else {
        return Row::new();
    };
    // The × names itself on hover (task 085); a dismiss is a
    // complementary action, so it reads neutral (task 086), like the
    // bookmark rows' remove ×.
    let dismiss = tooltip(
        button(text("×"))
            .on_press(on_dismiss())
            .class(cosmic::theme::iced::Button::Secondary),
        text("Dismiss"),
        cosmic::iced::widget::tooltip::Position::Top,
    );
    row![text(failure).width(Length::Fill), dismiss].padding(8)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A theme with the runtime frost flag on — the flag the
    /// compositor's `BlurEnabled` action flips on the live theme.
    fn frosted_theme() -> cosmic::theme::Theme {
        cosmic::theme::Theme {
            transparent: true,
            ..cosmic::theme::Theme::dark()
        }
    }

    /// The pane class's style under a theme: the class always is the
    /// `Custom` variant, whose closure is the pane's appearance —
    /// calling it with a constructed theme is how the tests read the
    /// surface color (the color object is the assertion target, per
    /// task 127's test plan).
    fn style_of(
        class: &cosmic::theme::Container,
        theme: &cosmic::theme::Theme,
    ) -> container::Style {
        match class {
            cosmic::theme::Container::Custom(style) => style(theme),
            _ => panic!("the pane's class is the Custom variant"),
        }
    }

    fn pane_style_of(theme: &cosmic::theme::Theme, color: Color) -> container::Style {
        style_of(&pane_container(color), theme)
    }

    #[test]
    fn frost_aware_is_identity_while_the_frost_is_off() {
        let theme = cosmic::theme::Theme::dark();
        assert_eq!(frost_aware(&theme, PANE_COLOR), PANE_COLOR);
    }

    #[test]
    fn frost_aware_keeps_the_hue_and_takes_the_theme_alpha() {
        let theme = frosted_theme();
        let frosted = frost_aware(&theme, PANE_COLOR);
        assert_eq!(
            (frosted.r, frosted.g, frosted.b),
            (PANE_COLOR.r, PANE_COLOR.g, PANE_COLOR.b)
        );
        assert_eq!(frosted.a, theme.cosmic().background(true).base.alpha);
    }

    #[test]
    fn the_pane_stays_opaque_while_the_frost_is_off() {
        let style = pane_style_of(&cosmic::theme::Theme::dark(), PANE_COLOR);
        assert_eq!(style.background, Some(Background::Color(PANE_COLOR)));
    }

    #[test]
    fn the_pane_carries_the_frost_alpha_while_the_frost_is_on() {
        let theme = frosted_theme();
        let style = pane_style_of(&theme, PANE_COLOR);
        let expected = Color {
            a: theme.cosmic().background(true).base.alpha,
            ..PANE_COLOR
        };
        assert_eq!(style.background, Some(Background::Color(expected)));
    }

    #[test]
    fn the_opaque_pane_ignores_the_frost() {
        // The content stand-ins (the pending page/thumbnail
        // placeholders) must not frost, even while the theme's frost is
        // on: they stand in for the opaque page/thumbnail.
        let theme = frosted_theme();
        let style = style_of(&pane_container_opaque(PANE_COLOR), &theme);
        assert_eq!(style.background, Some(Background::Color(PANE_COLOR)));
    }
}
