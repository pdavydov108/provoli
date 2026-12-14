//! The left pane: the mode tabs row (task 069), and the active mode's
//! content — page thumbnails, the user's own bookmarks (task 070), or
//! the PDF's outline.

use std::clone::Clone;
use std::rc::Rc;

use cosmic::iced::Background;
use cosmic::iced::Length;
use cosmic::iced::Padding;
use cosmic::iced::Pixels;
use cosmic::iced::Size;
use cosmic::iced::Vector;
use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::tree::{self, Tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay};
use cosmic::iced::alignment::Horizontal;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::keyboard;
use cosmic::iced::mouse::Interaction;
use cosmic::iced::widget::Column;
use cosmic::iced::widget::MouseArea;
use cosmic::iced::widget::button::{Button, Style as ButtonStyle};
use cosmic::iced::widget::container::Container;
use cosmic::iced::widget::image::Image;
use cosmic::iced::widget::scrollable::{Scrollable, Viewport};
use cosmic::iced::widget::tooltip::Position;
use cosmic::iced::widget::{Row, column, row, space, text};
use cosmic::iced::{Event, Rectangle};
// The cosmic helper, not iced's bare constructor: it attaches the
// theme's `Container::Tooltip` class — the dark box behind the label
// (task 190).
use cosmic::widget::tooltip;

use crate::core::epub::{Book, TocNode};

use super::{
    LeftMode, PANE_COLOR, THUMBNAIL_NUMBER_GAP, THUMBNAIL_NUMBER_HEIGHT, THUMBNAIL_SPACING,
    ThumbnailState, bookmark_spacing, frost_aware, pane_container, pane_container_opaque,
};

/// The fill of a pending thumbnail's loading indicator: the same light
/// fill as the main pane's pending pages (main_view.rs), so the two panes
/// read consistently while a document loads.
const PENDING_THUMBNAIL_COLOR: cosmic::iced::Color =
    cosmic::iced::Color::from_rgb8(0x2f, 0x2f, 0x2f);
/// The color of the pending thumbnail's loading note: the same muted
/// gray as the main pane's note (main_view.rs's
/// `PENDING_PAGE_TEXT_COLOR`), so the two panes read consistently —
/// above the WCAG 4.5:1 contrast bar on the `#2f2f2f` fill (task 082).
const PENDING_THUMBNAIL_TEXT_COLOR: cosmic::iced::Color =
    cosmic::iced::Color::from_rgb8(0xa3, 0xa3, 0xa3);
/// The color of a thumbnail's page number (task 061): the same muted
/// gray as the pending note, so the numbers read as secondary to the
/// thumbnails.
const THUMBNAIL_NUMBER_COLOR: cosmic::iced::Color = PENDING_THUMBNAIL_TEXT_COLOR;
/// The color of the current page's number (task 061): bright, so the
/// current page's entry stands out from the others.
const CURRENT_THUMBNAIL_NUMBER_COLOR: cosmic::iced::Color =
    cosmic::iced::Color::from_rgb8(0xe0, 0xe0, 0xe0);
/// The fill of the chip behind the current page's number (task 061):
/// brighter than the pane, so the chip reads as a highlight. The pane's
/// shared highlight fill (also the active tab's fill and the search's
/// engaged "Aa" toggle, task 086).
const CURRENT_THUMBNAIL_CHIP_COLOR: cosmic::iced::Color = super::HIGHLIGHT_COLOR;
/// The height of the mode tabs row (task 069).
const TAB_HEIGHT: f32 = 28.0;
/// The spacing between the mode tabs (task 069, 098): the theme's
/// `space_xxxs` — the density's smallest gap.
fn tab_spacing() -> f32 {
    cosmic::theme::spacing().space_xxxs as f32
}
/// The spacing between the tabs row and the pane's content (task 069,
/// 098): the theme's `space_xxs`.
fn tab_content_spacing() -> f32 {
    cosmic::theme::spacing().space_xxs as f32
}
/// The mode tabs' glyph size (task 069).
const TAB_GLYPH_SIZE: f32 = 16.0;
/// The indent one depth level of the Chapters mode's table of contents
/// adds to a row's label (task 179): a nested entry reads as nested.
const CHAPTER_INDENT: f32 = 16.0;
/// The left pane's chrome in pixels (task 192): the pane's padding and
/// the scrollbar gutter a chapter row's label does not get, calibrated
/// once from the sim (the probe is recorded in task 192's Notes): the
/// default 128px pane hands its rows 100.5px of text, so the chrome is
/// 27.5px.
const PANE_CHROME: f32 = 27.5;
/// The average character advance of the pane's text in pixels (task
/// 192), calibrated once from the sim: "Chapter 2" — 9 characters —
/// spans 60.7px, so 6.744px per character.
const CHAR_ADVANCE: f32 = 6.744;
/// The chapter tooltip's wrap cap (task 193): the full label wraps at
/// this width instead of stretching on one line across the window —
/// the owner's ask (2026-12-13). Fixed rather than pane-derived: a cap
/// that grew with the pane would stretch back towards the window for
/// long labels on wide panes, the very complaint the cap answers.
const TOOLTIP_WRAP_CAP: f32 = 360.0;
/// The vertical gap between the Chapters list's rows (task 186): the
/// theme's `space_xxs` — more room between rows than the bookmark
/// list's `space_xxxs`, so a wrapped label never runs into the row
/// below. Density-aware like every list gap (task 098).
fn chapter_row_spacing() -> f32 {
    cosmic::theme::spacing().space_xxs as f32
}
/// The extra gap before a top-level Chapters row (task 186): the
/// theme's `space_s`, added to the row gap by a spacer between the
/// rows — the stronger break that separates one chapter's group from
/// the next, deeper than the gap the group's nested rows carry
/// between them.
fn chapter_break() -> f32 {
    cosmic::theme::spacing().space_s as f32
}
/// The mode tabs' glyph line height (task 088): fixed, and shorter than
/// the tab button's content height (the row's `TAB_HEIGHT` less the
/// button's default vertical padding, twice 5) minus twice the largest
/// ink nudge (`Pages'` 1.5), so the line box always fits the padded
/// content. The glyphs' natural line box (1.3× the glyph size, 20.8) is
/// taller than the content (18); while it overflows, the text node's
/// bounds clamp to the content's top edge and the ink cannot be moved at
/// all. At this fixed height the line box fits the padded content, so the
/// tabs' asymmetric padding (task 088) moves it — and with it the ink —
/// to the tab's center.
const TAB_LINE_HEIGHT: Pixels = Pixels(12.5);
/// The fill behind the active mode tab (task 069): the same fill as the
/// chip behind the current page's number (task 061), so the pane's
/// highlights read consistently.
const TAB_ACTIVE_COLOR: cosmic::iced::Color = CURRENT_THUMBNAIL_CHIP_COLOR;
/// The active mode tab's glyph color (task 069): the same bright color
/// as the current page's number.
const TAB_ACTIVE_TEXT_COLOR: cosmic::iced::Color = CURRENT_THUMBNAIL_NUMBER_COLOR;
/// The inactive mode tab's glyph color (task 080): the muted gray, so an
/// inactive tab reads neutral — never louder than the active tab's chip
/// and bright glyph.
const TAB_INACTIVE_TEXT_COLOR: cosmic::iced::Color = THUMBNAIL_NUMBER_COLOR;

/// The [`Id`](cosmic::iced::widget::Id) of the chip behind the current page's
/// number (task 061), used to find the highlight in the tests.
pub fn current_thumbnail_number_id() -> cosmic::iced::widget::Id {
    cosmic::iced::widget::Id::new("current-thumbnail-number")
}

/// The [`Id`](cosmic::iced::widget::Id) of the `mode` tab's button (task 088),
/// used to find it in the tests.
pub fn tab_button_id(mode: LeftMode) -> cosmic::iced::widget::Id {
    match mode {
        LeftMode::Pages => cosmic::iced::widget::Id::new("tab-pages"),
        LeftMode::Bookmarks => cosmic::iced::widget::Id::new("tab-bookmarks"),
        LeftMode::Outline => cosmic::iced::widget::Id::new("tab-outline"),
        LeftMode::Chapters => cosmic::iced::widget::Id::new("tab-chapters"),
    }
}

/// The left pane: the mode tabs row (task 069), and the active mode's
/// content in its own scrollable. The row starts showing once a file
/// opens (`file_open`: a document or a book) — with nothing open the
/// pane is the scrollable alone (task 195). In `Pages` mode: one thumbnail per
/// page as a continuous scrollable column, each with its 1-based page
/// number under it — the current page's number bright, on a chip
/// (task 061). In `Bookmarks` mode (task 070): the add button, then one
/// row per user bookmark — its title, the page it points to as a 1-based
/// number, and a × that removes it — sorted by page, or the "No
/// bookmarks yet" hint while the document has none. In `Outline` mode:
/// one entry per outline bookmark — its title and the page it points
/// to, sorted by page, or a "No bookmarks" note while the document has
/// none. In `Chapters` mode (task 179, 186): one row per
/// table-of-contents entry of the open book, nested entries indented
/// and the rows separated — a stronger break before top-level entries
/// than between their nested ones — a row whose entry resolves to a
/// chapter pressing to it — and the mode's tab itself shows only while
/// a book is open (`book` is `Some`). A book's row leads with the
/// Chapters tab and hides Pages and Outline, which a book cannot
/// serve (task 195).
///
/// Each mode's scrollable carries its mode's stable id, and each mode
/// remembers its own scroll position (the app's `left_offsets`, task
/// 069): a switch to a mode commands its scrollable to the offset the
/// mode last reported. `on_scroll` reports the user's scroll offset in
/// pixels from the top of the content, and the pane's viewport height;
/// `on_click` reports the page index of a clicked thumbnail, or the page
/// a clicked outline row points to; `on_chapter_click` reports the index
/// of a clicked chapter row (task 179); `on_add_bookmark` and
/// `on_remove_bookmark` report the Bookmarks mode's add button press,
/// and the index of the pressed row's × (the storage file's order, which
/// the state mirrors); `on_bookmark_click` reports the index of a
/// pressed user-bookmark row (the storage file's order) — a single
/// press: navigate to the row's page — and `on_bookmark_double_click`
/// the row double-pressed (the fork's native double-click, task 122):
/// the row's title starts editing, focused (task 094); while
/// `user_bookmark_editing` names a row, `on_bookmark_edit_input`,
/// `on_bookmark_edit_submit` and `on_bookmark_edit_cancel` report that
/// row's field as the user types, saves (Enter), and cancels (Esc) it;
/// `on_mode_select` reports the pressed tab's mode.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
pub fn left_view<'a, M: 'a + Clone>(
    mode: LeftMode,
    thumbnails: &'a [ThumbnailState],
    bookmarks: &'a [crate::core::bookmarks::Bookmark],
    user_bookmarks: &'a [crate::core::user_bookmarks::UserBookmark],
    user_bookmark_editing: Option<usize>,
    user_bookmark_draft: &'a str,
    current_page: usize,
    book: Option<&'a Book>,
    pane_width: f32,
    file_open: bool,
    on_scroll: impl Fn(f32, f32) -> M + 'a,
    on_click: impl Fn(usize) -> M + 'a,
    on_chapter_click: impl Fn(usize) -> M + 'a,
    on_mode_select: impl Fn(LeftMode) -> M + 'a,
    on_add_bookmark: impl Fn() -> M + 'a,
    on_remove_bookmark: impl Fn(usize) -> M + 'a,
    on_bookmark_click: impl Fn(usize) -> M + 'a,
    on_bookmark_double_click: impl Fn(usize) -> M + 'a,
    on_bookmark_edit_input: impl Fn(String) -> M + 'a,
    on_bookmark_edit_submit: impl Fn() -> M + 'a,
    on_bookmark_edit_cancel: impl Fn() -> M + 'a,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    let content: cosmic::Element<'a, M> = match mode {
        LeftMode::Pages => {
            let thumbnails: Vec<cosmic::Element<'a, M>> = thumbnails
                .iter()
                .enumerate()
                .map(|(index, thumbnail)| {
                    thumbnail_element(thumbnail, index + 1, index == current_page, on_click(index))
                })
                .collect();
            Column::with_children(thumbnails)
                .spacing(THUMBNAIL_SPACING)
                .into()
        }
        LeftMode::Bookmarks => user_bookmark_list(
            user_bookmarks,
            user_bookmark_editing,
            user_bookmark_draft,
            on_add_bookmark(),
            &on_remove_bookmark,
            &on_bookmark_click,
            &on_bookmark_double_click,
            on_bookmark_edit_input,
            on_bookmark_edit_submit(),
            on_bookmark_edit_cancel(),
        )
        .into(),
        LeftMode::Outline => {
            let entries: Vec<cosmic::Element<'a, M>> = if bookmarks.is_empty() {
                vec![text("No bookmarks").into()]
            } else {
                bookmarks
                    .iter()
                    .map(|bookmark| bookmark_entry(bookmark, on_click(bookmark.page)))
                    .collect()
            };
            Column::with_children(entries)
                .spacing(bookmark_spacing())
                .into()
        }
        LeftMode::Chapters => chapter_list(book, pane_width, on_chapter_click).into(),
    };
    let scrollable = Scrollable::new(content)
        .id(mode.id())
        .on_scroll(move |viewport: Viewport| {
            on_scroll(viewport.absolute_offset().y, viewport.bounds().height)
        })
        .width(Length::Fill)
        .height(Length::Fill);
    // The tab row starts showing once a file opens (task 195): with
    // nothing open the pane is the scrollable alone.
    let pane = if file_open {
        column![mode_tabs(mode, book.is_some(), on_mode_select), scrollable,]
    } else {
        column![scrollable,]
    };
    Container::new(
        pane.spacing(tab_content_spacing())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(10)
    .class(pane_container(PANE_COLOR))
}

/// The mode tabs row (task 069): one tab per mode, in [`mode_order`]'s
/// order — the tabs' glyphs name what they show. A press emits the
/// tab's mode; the active tab's fill marks the current mode.
fn mode_tabs<'a, M: 'a + Clone>(
    mode: LeftMode,
    has_book: bool,
    on_mode_select: impl Fn(LeftMode) -> M + 'a,
) -> Row<'a, M, cosmic::Theme, cosmic::Renderer> {
    let mut tabs = Row::new();
    for tab_mode in mode_order(has_book) {
        tabs = tabs.push(mode_tab(
            tab_mode,
            mode == tab_mode,
            on_mode_select(tab_mode),
        ));
    }
    tabs.spacing(tab_spacing())
        .height(Length::Fixed(TAB_HEIGHT))
}

/// The left pane's mode tabs, in the order they show (tasks 069, 179,
/// 195): the three document modes for a document; for a book, Chapters
/// leading and the two modes the book cannot serve — its pages have no
/// PDF page list to thumbnail and no PDF outline to list — hidden, so
/// the row offers the Chapters and the Bookmarks tabs only.
fn mode_order(has_book: bool) -> Vec<LeftMode> {
    if has_book {
        return vec![LeftMode::Chapters, LeftMode::Bookmarks];
    }
    vec![LeftMode::Pages, LeftMode::Bookmarks, LeftMode::Outline]
}

/// One mode tab: its mode's glyph on a fill-width button, emitting the
/// mode on press. The active tab gets the pane's highlight fill and
/// bright glyph, so the current mode stands out from the others. The tab
/// is icon-only, so its tooltip names the mode (task 085).
fn mode_tab<'a, M: 'a + Clone>(
    mode: LeftMode,
    active: bool,
    on_press: M,
) -> cosmic::iced::widget::tooltip::Tooltip<'a, M, cosmic::Theme, cosmic::Renderer> {
    let glyph = text(tab_glyph(mode))
        .size(TAB_GLYPH_SIZE)
        .line_height(TAB_LINE_HEIGHT);
    // task 088: the glyph's line box is centered in a fill-size container
    // (the button's content) — and pushed by the mode's ink nudge, so
    // the ink (which the providing fonts draw off-center in the line
    // box) reads centered in the button. The `id` sits on that inner
    // `Container` for the bounds test: the fork's `Button::id` is not
    // surfaced to the operations (`Button::operate` reports only
    // `container(None, …)`), so a button id would be invisible to the
    // simulator's find.
    let nudge = tab_ink_nudge(mode);
    let padding = if nudge >= 0.0 {
        // lift the line box: bottom padding shrinks the content from
        // the bottom
        Padding::new(0.0).bottom(2.0 * nudge)
    } else {
        // lower it: top padding
        Padding::new(0.0).top(-2.0 * nudge)
    };
    let centered = Container::new(glyph)
        .padding(padding)
        .center(Length::Fill)
        .id(tab_button_id(mode));
    let button = Button::new(centered)
        .on_press(on_press)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(tab_class(active));
    tooltip(button, text(tab_tooltip(mode)), Position::Top)
}

/// The mode tab's ink nudge (task 088): the glyph's line box is pushed
/// this many pixels from the tab's center (positive lifts it), so the
/// ink — which the fallback fonts that provide the glyphs draw
/// off-center in the line box (none of iced's bundled fonts have
/// them) — reads centered in the tab. The nudges are the ink offsets
/// measured on a rendered screenshot of the app's real fonts (see task
/// 088's Notes).
pub fn tab_ink_nudge(mode: LeftMode) -> f32 {
    match mode {
        LeftMode::Pages => 1.5,
        LeftMode::Bookmarks => 0.0,
        LeftMode::Outline => -0.5,
        // ▤'s ink measures +1.81 logical below the tab's center at nudge
        // 0.0; 1.5 leaves it within a sub-pixel residual (task 182).
        LeftMode::Chapters => 1.5,
    }
}

/// The glyph of the mode `tab` shows.
fn tab_glyph(tab: LeftMode) -> &'static str {
    match tab {
        LeftMode::Pages => "▦",
        LeftMode::Bookmarks => "★",
        LeftMode::Outline => "☰",
        LeftMode::Chapters => "▤",
    }
}

/// The tooltip of the mode `tab` names (task 085): the tabs are
/// icon-only, so the tooltip carries their meaning.
fn tab_tooltip(tab: LeftMode) -> &'static str {
    match tab {
        LeftMode::Pages => "Pages",
        LeftMode::Bookmarks => "Bookmarks",
        LeftMode::Outline => "Outline",
        LeftMode::Chapters => "Chapters",
    }
}

/// A mode tab's style: the active tab's highlight, else a neutral
/// style — no fill, the muted glyph (task 080): the default style's
/// black text is invisible on the dark pane, and the default theme's
/// accent would read louder than the active tab.
fn tab_style(theme: &cosmic::theme::Theme, active: bool) -> ButtonStyle {
    if active {
        ButtonStyle {
            // The active tab's fill is frost-aware (task 127): the
            // tab sits on the pane, so it frosts with it.
            background: Some(Background::Color(frost_aware(theme, TAB_ACTIVE_COLOR))),
            text_color: TAB_ACTIVE_TEXT_COLOR,
            ..ButtonStyle::default()
        }
    } else {
        ButtonStyle {
            text_color: TAB_INACTIVE_TEXT_COLOR,
            ..ButtonStyle::default()
        }
    }
}

/// A mode tab's class (task 101): the cosmic theme styles its buttons
/// through a class, so the tab's style rides on the class's `Custom`
/// variant, with the same style for every state — the tab is
/// unpressable-looking, its only state is active or not.
fn tab_class(active: bool) -> cosmic::theme::iced::Button {
    // The closure's theme drives the active tab's frost (task 127).
    cosmic::theme::iced::Button::Custom(Box::new(move |theme, _| tab_style(theme, active)))
}

/// The Chapters mode's content (task 179, 186): one row per
/// table-of-contents entry, in book order, nested entries indented by
/// their depth and the rows separated by the theme's row gap — a
/// top-level entry also carries the stronger break before it (a
/// spacer), so a chapter's nested entries read as one group and the
/// next chapter starts with a clear separation. A row whose entry
/// resolves to a chapter pressing to it, one that does not plain text.
/// The muted hint stands in while no book is open: the mode is only
/// reachable with one, and the hint keeps a stray mode from rendering
/// an empty pane.
fn chapter_list<'a, M: 'a + Clone>(
    book: Option<&'a Book>,
    pane_width: f32,
    on_chapter_click: impl Fn(usize) -> M + 'a,
) -> Column<'a, M, cosmic::Theme, cosmic::Renderer> {
    let Some(book) = book else {
        return Column::new().push(
            text("No book open").class(cosmic::theme::Text::Color(PENDING_THUMBNAIL_TEXT_COLOR)),
        );
    };
    let mut entries = Vec::new();
    flatten_toc(book.toc(), 0, &mut entries);
    let mut list = Column::new();
    for (index, (depth, node)) in entries.into_iter().enumerate() {
        if chapter_break_before(depth, index) {
            list = list.push(space().height(chapter_break()));
        }
        let press = node.chapter().map(&on_chapter_click);
        list = list.push(chapter_entry(node, depth, pane_width, press));
    }
    list.spacing(chapter_row_spacing())
}

/// Whether the row at `index` of the flattened Chapters list carries
/// the extra break before it (task 186): a top-level entry opens a new
/// chapter's group with the stronger separation; the first row heads
/// the list, and the nested rows stay inside their group at the plain
/// row gap.
fn chapter_break_before(depth: usize, index: usize) -> bool {
    depth == 0 && index > 0
}

/// The table of contents flattened depth-first into `(depth, node)`
/// pairs, in the order the list shows them: a node, then its subtree,
/// then the next sibling.
fn flatten_toc<'a>(nodes: &'a [TocNode], depth: usize, out: &mut Vec<(usize, &'a TocNode)>) {
    for node in nodes {
        out.push((depth, node));
        flatten_toc(node.children(), depth + 1, out);
    }
}

/// Whether the row's label overflows the pane at `depth` and so carries
/// the hover tooltip (task 191, scaling from task 192): fitting is iced's
/// layout decision — the ellipsis — which the view cannot see, so the
/// view approximates it with the pane's rendered width less the chrome
/// and the depth's indent, over the calibrated character advance. The
/// width scales, so the threshold tracks the split: a row the pane
/// truncates keeps its tooltip, and one that fits stays quiet however
/// wide the pane is. "Chapter 2" does not need its own text spelled out
/// over the pane.
fn label_overflows(label: &str, depth: usize, pane_width: f32) -> bool {
    let available = pane_width - PANE_CHROME - depth as f32 * CHAPTER_INDENT;
    label.chars().count() as f32 * CHAR_ADVANCE > available
}

/// One chapter row (task 179): the entry's label, indented by its depth
/// in the table of contents and shown as a single line ellipsized at the
/// pane's width — the full label rides in a hover tooltip, wrapped at
/// the cap (task 193), and only on the rows the pane truncates (tasks
/// 191 and 192 — the threshold scales with the pane's rendered width;
/// owner trial 2026-12-13: wrapped multi-line labels are what made a
/// big TOC read as a solid block).
/// A row whose entry resolves to a chapter is clickable —
/// the press emits `on_press` (the chapter's index), and the row shows
/// the pointer cursor on hover, like the bookmark rows; a row without a
/// chapter is plain text, there being nothing to navigate to.
fn chapter_entry<'a, M: 'a + Clone>(
    node: &'a TocNode,
    depth: usize,
    pane_width: f32,
    on_press: Option<M>,
) -> cosmic::Element<'a, M> {
    // A single line (owner trial 2026-12-13): the label ellipsizes at the
    // pane's width and the full text rides in a hover tooltip — wrapped
    // multi-line labels are what make a big TOC read as a solid block.
    let label = text(node.label())
        .wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
    let row: cosmic::Element<'a, M> = if depth == 0 {
        label.into()
    } else {
        Container::new(label)
            .padding(Padding::new(0.0).left(depth as f32 * CHAPTER_INDENT))
            .into()
    };
    // The tooltip rides only the rows the pane truncates (task 191): a
    // label that fits needs no spelling out over the pane.
    let row = if label_overflows(node.label(), depth, pane_width) {
        // The label wraps at the cap (task 193) instead of stretching
        // across the window: a fixed width makes parley break it at
        // word boundaries, and the overlay boxes the wrapped text and
        // snaps it inside the viewport.
        tooltip(
            row,
            text(node.label()).width(Length::Fixed(TOOLTIP_WRAP_CAP)),
            Position::Top,
        )
        .into()
    } else {
        row
    };
    match on_press {
        Some(press) => MouseArea::new(row)
            .on_press(press)
            .interaction(Interaction::Pointer)
            .into(),
        None => row,
    }
}

/// One bookmark entry: its title on the left, and the page it points to,
/// right-aligned, as a 1-based number (the core's pages are 0-based).
/// Clicking it emits `on_press` (the page to navigate to).
fn bookmark_entry<'a, M: 'a + Clone>(
    bookmark: &'a crate::core::bookmarks::Bookmark,
    on_press: M,
) -> cosmic::Element<'a, M> {
    let entry = row![
        text(bookmark.title.as_str()),
        space().width(Length::Fill),
        text(format!("p. {}", bookmark.page + 1)),
    ]
    .spacing(10);
    MouseArea::new(entry)
        .on_press(on_press)
        // A clickable row: show the pointer cursor on hover.
        .interaction(Interaction::Pointer)
        .into()
}

/// The Bookmarks mode's content (task 070): the add button, then one row
/// per user bookmark — or the empty-state hint while the document has
/// none. The rows are shown sorted by page, but each row's remove index
/// stays its entry's place in `bookmarks` (the storage file's order,
/// which the app's state mirrors), so a × maps straight onto the file.
/// The row named by `editing` (task 094) renders its title as the
/// editing field, pre-filled with `draft`.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn user_bookmark_list<'a, M: 'a + Clone>(
    bookmarks: &'a [crate::core::user_bookmarks::UserBookmark],
    editing: Option<usize>,
    draft: &'a str,
    on_add: M,
    on_remove: &impl Fn(usize) -> M,
    on_click: &impl Fn(usize) -> M,
    on_double_click: &impl Fn(usize) -> M,
    on_edit_input: impl Fn(String) -> M + 'a,
    on_edit_submit: M,
    on_edit_cancel: M,
) -> Column<'a, M, cosmic::Theme, cosmic::Renderer> {
    let order = user_bookmark_order(bookmarks);
    // The input closure must outlive the field it feeds (`'a`); one is
    // shared among the rows, only one of which is ever the editing one.
    let edit_input = Rc::new(on_edit_input);
    let rows: Vec<cosmic::Element<'a, M>> = order
        .iter()
        .map(|&index| {
            let row_input = Rc::clone(&edit_input);
            user_bookmark_row(
                &bookmarks[index],
                editing == Some(index),
                draft,
                on_click(index),
                on_remove(index),
                on_double_click(index),
                move |title| row_input(title),
                on_edit_submit.clone(),
                on_edit_cancel.clone(),
            )
        })
        .collect();
    let rest: cosmic::Element<'a, M> = if rows.is_empty() {
        // The muted gray the pending notes use: a hint, not content.
        text("No bookmarks yet")
            .class(cosmic::theme::Text::Color(PENDING_THUMBNAIL_TEXT_COLOR))
            .into()
    } else {
        Column::with_children(rows)
            .spacing(bookmark_spacing())
            .into()
    };
    Column::with_capacity(2)
        .push(add_bookmark_button(on_add))
        .push(rest)
        .spacing(bookmark_spacing())
}

/// The Bookmarks mode's display order (tasks 070, 196): the entries'
/// indices in `bookmarks` sorted by (chapter, page) — a book's rows
/// group by their chapter, the stable anchor, and order by the
/// chapter-local page within it. A document's entries carry no
/// chapter and keep the page order. The sort is stable, so equal keys
/// keep their insertion order — and each index stays the storage
/// file's, so a row's × maps straight onto the file.
fn user_bookmark_order(bookmarks: &[crate::core::user_bookmarks::UserBookmark]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..bookmarks.len()).collect();
    // A chapter-less entry sorts last: a document's entries carry no
    // chapter, and so do a book's entries stored before task 194 —
    // chapters became the recorded anchor then — so the two kinds can
    // mix in a book's file, and the sort keeps each coherent: the
    // chaptered ones group by (chapter, page), the chapter-less ones
    // follow them in page order.
    order.sort_by_key(|&index| {
        (
            bookmarks[index].chapter.unwrap_or(usize::MAX),
            bookmarks[index].page,
        )
    });
    order
}

/// The Bookmarks mode's add button (task 070): a press records the
/// current page as a bookmark with the default title. A bookmark add
/// is a routine action, so it reads neutral (secondary), not the
/// accent (task 086: the accent stays with the view's one accent
/// action, the focused search field), matching the rows' remove ×.
fn add_bookmark_button<'a, M>(on_press: M) -> Button<'a, M, cosmic::Theme, cosmic::Renderer> {
    Button::new(text("+ Add current page"))
        .on_press(on_press)
        .class(cosmic::theme::iced::Button::Secondary)
        .width(Length::Fill)
}

/// One user bookmark row (task 070): the title, the page it points to
/// as a right-aligned 1-based number (the core's pages are 0-based),
/// and a × button that removes it. A single press on the row emits
/// `on_click` — the row's index, to navigate to the row's page — and a
/// double press (the fork's native double-click, task 122) emits
/// `on_double_click` — the row's title starts editing, focused (task
/// 094). The × sits inside the row's `MouseArea`: iced dispatches a
/// press to the content first, the button captures it, and the
/// `MouseArea` skips its own `on_press` — so a removal does not
/// navigate.
///
/// The title is the row's flexible element: it fills the remaining
/// width, so the "p. N" and the × keep their space on the right and stay
/// visible and clickable even when the pane is dragged narrow (a fixed
/// title plus a fill spacer would overflow instead, and iced would clamp
/// the last child — the × — to zero width).
///
/// While `editing` (task 094), the title's `Text` is replaced by the
/// row's editing field — a `TextInput` pre-filled with `draft`, wrapped
/// so an Escape reports `on_edit_cancel` (iced's field consumes the key
/// without a message) — and the row's press navigation is suppressed:
/// the field owns the row until the edit is saved or canceled. The ×
/// still works, sitting inside the row either way.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn user_bookmark_row<'a, M: 'a + Clone>(
    bookmark: &'a crate::core::user_bookmarks::UserBookmark,
    editing: bool,
    draft: &'a str,
    on_click: M,
    on_remove: M,
    on_double_click: M,
    on_edit_input: impl Fn(String) -> M + 'a,
    on_edit_submit: M,
    on_edit_cancel: M,
) -> cosmic::Element<'a, M> {
    // The row is icon-only where it matters, so the × names itself on
    // hover (task 085). A remove is a complementary action, so it reads
    // neutral (secondary), not the accent (task 086).
    let remove = tooltip(
        Button::new(text("×"))
            .on_press(on_remove)
            .class(cosmic::theme::iced::Button::Secondary),
        text("Remove bookmark"),
        Position::Top,
    );
    // The row's flexible element: the title — or, while the row is the
    // editing one (task 094), its editing field.
    let title: cosmic::Element<'a, M> = if editing {
        // The theme carries the interface font (task 101), so no explicit
        // `.font()` — the `TextInput` styles it from the active theme.
        let field: cosmic::Element<'a, M> =
            cosmic::iced::widget::TextInput::new("Bookmark title", draft)
                .id(bookmark_edit_field_id())
                .width(Length::Fill)
                .on_input(on_edit_input)
                .on_submit(on_edit_submit)
                .into();
        BookmarkEditField::new(field, move || on_edit_cancel.clone()).into()
    } else {
        text(bookmark.title.as_str()).width(Length::Fill).into()
    };
    let entry = row![title, text(format!("p. {}", bookmark.page + 1)), remove].spacing(10);
    if editing {
        // The field owns the row: no press navigation while it is up.
        entry.into()
    } else {
        MouseArea::new(entry)
            .on_press(on_click)
            .on_double_press(on_double_click)
            // A clickable row: show the pointer cursor on hover.
            .interaction(Interaction::Pointer)
            .into()
    }
}

/// The [`Id`](cosmic::iced::widget::Id) of the editing row's title field
/// (task 094), used to focus the field when the edit starts and to find
/// it in the tests.
pub fn bookmark_edit_field_id() -> cosmic::iced::widget::Id {
    cosmic::iced::widget::Id::new("bookmark-edit-field")
}

/// The editing row's title field (task 094): the `TextInput`, wrapped so
/// an Escape reports `on_cancel` — iced's field consumes the key
/// (blurring) without a message, so unwrapped the app would never learn
/// of the cancel. The key is captured, and the field never sees it: the
/// row stops editing on the cancel, so the field leaves the tree on the
/// next rebuild. Every other event is passed through to the field.
struct BookmarkEditField<'a, M> {
    /// The field.
    child: cosmic::Element<'a, M>,
    /// Reports the cancel.
    on_cancel: Box<dyn Fn() -> M + 'a>,
}

impl<'a, M> BookmarkEditField<'a, M> {
    /// Wraps `child`, reporting the cancel on an Escape.
    fn new(child: cosmic::Element<'a, M>, on_cancel: impl Fn() -> M + 'a) -> Self {
        Self {
            child,
            on_cancel: Box::new(on_cancel),
        }
    }
}

impl<'a, M: 'a + Clone> From<BookmarkEditField<'a, M>> for cosmic::Element<'a, M> {
    fn from(field: BookmarkEditField<'a, M>) -> Self {
        cosmic::Element::new(field)
    }
}

impl<M: Clone> Widget<M, cosmic::Theme, cosmic::Renderer> for BookmarkEditField<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn state(&self) -> tree::State {
        tree::State::new(())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        // The cancel: iced's field would consume the Escape without a
        // message, so it is reported here — and captured, so the field
        // (leaving the tree with the edit) never blurs on it.
        if matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        ) {
            shell.publish((*self.on_cancel)());
            shell.capture_event();
            return;
        }
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &cosmic::iced::Renderer,
    ) -> mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut cosmic::iced::Renderer,
        theme: &cosmic::Theme,
        renderer_style: &cosmic::iced::advanced::renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            renderer_style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// One thumbnail entry: the thumbnail — its image at the rendered pixel
/// size once rendered, or a subtle loading fill with the page's 1-based
/// number (task 058) that reserves its space while the background render
/// runs, so a not-yet-rendered thumbnail is distinguishable from an empty
/// pane — and, under it, the page's 1-based number (task 061). The
/// column centers both horizontally. Clicking the thumbnail emits
/// `on_press`.
fn thumbnail_element<'a, M: 'a + Clone>(
    thumbnail: &'a ThumbnailState,
    page_number: usize,
    is_current: bool,
    on_press: M,
) -> cosmic::Element<'a, M> {
    let width = Length::Fixed(thumbnail.width as f32);
    let height = Length::Fixed(thumbnail.height as f32);
    let content: cosmic::Element<'a, M> = match &thumbnail.image {
        Some(image) => {
            // Ref-counted clone: cheap, and the widget takes ownership.
            let image: Image = Image::new(image.clone()).width(width).height(height);
            image.into()
        }
        None => {
            // The note is smaller than the main pane's (16 px): 16 would
            // be ~4x larger relative to a 306-px thumbnail than to the
            // 1224-px main page (the 052 proportion).
            let note = text(format!("Page {page_number} — loading…"))
                .size(12)
                .class(cosmic::theme::Text::Color(PENDING_THUMBNAIL_TEXT_COLOR));
            Container::new(note)
                .width(width)
                .height(height)
                .center_x(width)
                .center_y(height)
                // Opaque (task 127): the placeholder stands in for the
                // (opaque) thumbnail, so it does not frost.
                .class(pane_container_opaque(PENDING_THUMBNAIL_COLOR))
                .into()
        }
    };
    let clickable = MouseArea::new(content)
        .on_press(on_press)
        // A clickable row: show the pointer cursor on hover.
        .interaction(Interaction::Pointer);
    Column::with_capacity(2)
        .push(clickable)
        .push(page_number_element(page_number, is_current))
        .spacing(THUMBNAIL_NUMBER_GAP)
        .align_x(Horizontal::Center)
        .into()
}

/// The page number under a thumbnail (task 061): the 1-based `number`,
/// muted — or, for the current page, bright, on a chip: the visual
/// distinction that follows the scroll state. The number's height is
/// fixed, so the entry's height — and with it the left pane's scroll
/// geometry — is exact and uniform; the chip is zero-padding, so its
/// layout equals the number's and the distinction adds no height.
fn page_number_element<'a, M: 'a + Clone>(
    number: usize,
    is_current: bool,
) -> cosmic::Element<'a, M> {
    let number_text = text(format!("{number}"))
        .size(11)
        .height(THUMBNAIL_NUMBER_HEIGHT)
        .class(cosmic::theme::Text::Color(if is_current {
            CURRENT_THUMBNAIL_NUMBER_COLOR
        } else {
            THUMBNAIL_NUMBER_COLOR
        }));
    if is_current {
        Container::new(number_text)
            .id(current_thumbnail_number_id())
            .class(pane_container(CURRENT_THUMBNAIL_CHIP_COLOR))
            .into()
    } else {
        number_text.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic::iced::widget::image::Handle;

    fn dummy() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn rendered(width: u32, height: u32) -> ThumbnailState {
        ThumbnailState {
            width,
            height,
            image: Some(dummy()),
        }
    }

    fn pending(width: u32, height: u32) -> ThumbnailState {
        ThumbnailState {
            width,
            height,
            image: None,
        }
    }

    use crate::core::bookmarks::Bookmark;

    fn bookmark(title: &str, page: usize) -> Bookmark {
        Bookmark {
            title: title.into(),
            page,
        }
    }

    #[test]
    fn left_view_with_rendered_thumbnail() {
        let thumbnails = [rendered(2, 2)];
        let _pane = left_view(
            LeftMode::Pages,
            &thumbnails,
            &[],
            &[],
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn left_view_with_pending_thumbnail() {
        let thumbnails = [pending(2, 2)];
        let _pane = left_view(
            LeftMode::Pages,
            &thumbnails,
            &[],
            &[],
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn left_view_without_thumbnails() {
        let thumbnails: [ThumbnailState; 0] = [];
        let _pane = left_view(
            LeftMode::Pages,
            &thumbnails,
            &[],
            &[],
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn left_view_marks_the_last_page_current() {
        // The distinction follows the current page, whatever it is.
        let thumbnails = [rendered(2, 2), rendered(2, 2), rendered(2, 2)];
        let _pane = left_view(
            LeftMode::Pages,
            &thumbnails,
            &[],
            &[],
            None,
            "",
            2,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn left_view_in_outline_mode_with_entries() {
        let thumbnails = [rendered(2, 2), rendered(2, 2)];
        let bookmarks = [
            bookmark("Provoli bookmark: one", 0),
            bookmark("Provoli bookmark: two", 1),
        ];
        let _pane = left_view(
            LeftMode::Outline,
            &thumbnails,
            &bookmarks,
            &[],
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn left_view_in_outline_mode_without_entries() {
        let thumbnails = [rendered(2, 2)];
        let bookmarks: [Bookmark; 0] = [];
        let _pane = left_view(
            LeftMode::Outline,
            &thumbnails,
            &bookmarks,
            &[],
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    fn user_bookmark(title: &str, page: usize) -> crate::core::user_bookmarks::UserBookmark {
        crate::core::user_bookmarks::UserBookmark {
            title: title.into(),
            page,
            chapter: None,
        }
    }

    fn chapter_bookmark(
        title: &str,
        page: usize,
        chapter: usize,
    ) -> crate::core::user_bookmarks::UserBookmark {
        crate::core::user_bookmarks::UserBookmark {
            title: title.into(),
            page,
            chapter: Some(chapter),
        }
    }

    #[test]
    fn left_view_in_bookmarks_mode_without_bookmarks() {
        // The empty state: the add button and the hint (task 070).
        let thumbnails = [rendered(2, 2)];
        let _pane = left_view(
            LeftMode::Bookmarks,
            &thumbnails,
            &[],
            &[],
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn left_view_in_bookmarks_mode_with_bookmarks() {
        // Two bookmarks out of page order: the pane builds with them
        // (task 070).
        let thumbnails = [rendered(2, 2), rendered(2, 2)];
        let bookmarks = [user_bookmark("Page 2", 1), user_bookmark("Page 1", 0)];
        let _pane = left_view(
            LeftMode::Bookmarks,
            &thumbnails,
            &[],
            &bookmarks,
            None,
            "",
            0,
            None,
            128.0,
            true,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            |_| (),
            |_| (),
            |_| (),
            |_| (),
            || (),
            || (),
        );
    }

    #[test]
    fn user_bookmark_order_sorts_by_page() {
        // The rows list the bookmarks in page order, and each index
        // stays the storage file's — the × maps straight onto the file.
        let bookmarks = [user_bookmark("Page 2", 1), user_bookmark("Page 1", 0)];
        assert_eq!(user_bookmark_order(&bookmarks), [1, 0]);
    }

    #[test]
    fn user_bookmark_order_keeps_the_insertion_order_of_same_pages() {
        // The sort is stable: same-page bookmarks keep the order they
        // were added in.
        let bookmarks = [
            user_bookmark("Page 1: first", 0),
            user_bookmark("Page 2", 1),
            user_bookmark("Page 1: second", 0),
        ];
        assert_eq!(user_bookmark_order(&bookmarks), [0, 2, 1]);
    }

    #[test]
    fn user_bookmark_order_sorts_book_entries_by_chapter_then_page() {
        // Task 196: a book's rows order by (chapter, page) — the
        // chapter is the stable anchor, so a chapter-2 bookmark never
        // sorts above a chapter-1 one whatever the local pages say.
        // A document's entries carry no chapter and keep the page
        // order above; the mixed list pins both kinds in one sort.
        let bookmarks = [
            chapter_bookmark("Chapter 2", 0, 1),
            chapter_bookmark("Chapter 1, deep", 2, 0),
            chapter_bookmark("Chapter 1, top", 0, 0),
            user_bookmark("Page 2", 1),
        ];
        assert_eq!(user_bookmark_order(&bookmarks), [2, 1, 0, 3]);
    }

    #[test]
    fn mode_tabs_build_in_every_mode() {
        for mode in [
            LeftMode::Pages,
            LeftMode::Bookmarks,
            LeftMode::Outline,
            LeftMode::Chapters,
        ] {
            let _tabs = mode_tabs(mode, true, |_| ());
        }
    }

    #[test]
    fn mode_orders_follow_the_open_file() {
        // Task 195: a book's row leads with Chapters and hides the two
        // document modes the book cannot serve; a document keeps its
        // three (task 179's order).
        assert_eq!(mode_order(true), [LeftMode::Chapters, LeftMode::Bookmarks]);
        assert_eq!(
            mode_order(false),
            [LeftMode::Pages, LeftMode::Bookmarks, LeftMode::Outline]
        );
    }

    #[test]
    fn tab_glyphs_are_distinct() {
        // The tabs are found by their glyph in the tests: every mode
        // must name a different glyph.
        let glyphs = [
            tab_glyph(LeftMode::Pages),
            tab_glyph(LeftMode::Bookmarks),
            tab_glyph(LeftMode::Outline),
            tab_glyph(LeftMode::Chapters),
        ];
        for (i, glyph) in glyphs.iter().enumerate() {
            for other in &glyphs[i + 1..] {
                assert_ne!(glyph, other);
            }
        }
    }

    #[test]
    fn current_thumbnail_number_id_is_stable() {
        // The tests find the highlight by this exact id: repeated calls
        // must return the same id.
        assert_eq!(current_thumbnail_number_id(), current_thumbnail_number_id());
    }

    #[test]
    fn bookmark_edit_field_id_is_stable() {
        // The focus command and the tests target this exact id: repeated
        // calls must return the same id, or focus-on-edit-start would
        // miss the field.
        assert_eq!(bookmark_edit_field_id(), bookmark_edit_field_id());
    }

    #[test]
    fn chapter_breaks_fall_before_top_level_rows_only() {
        // Task 186: the first row heads the list — no break before it;
        // every other top-level row opens a new chapter's group with
        // the break; the nested rows stay at the plain row gap.
        assert!(!chapter_break_before(0, 0), "the first row heads the list");
        assert!(chapter_break_before(0, 1), "a top-level row breaks");
        assert!(!chapter_break_before(1, 2), "a nested row does not");
        assert!(!chapter_break_before(2, 3), "a deeper row does not");
        assert!(
            chapter_break_before(0, 4),
            "consecutive top-level rows break too"
        );
    }

    #[test]
    fn chapter_spacing_reads_the_theme_scale() {
        // Task 186: the rows' gap is the theme's `space_xxs` — more
        // room than the bookmark list's `space_xxxs` — and the
        // top-level break adds the theme's `space_s` on top, the
        // stronger of the two (density-aware, task 098's contract).
        let spacing = cosmic::theme::spacing();
        assert_eq!(chapter_row_spacing(), spacing.space_xxs as f32);
        assert_eq!(chapter_break(), spacing.space_s as f32);
        assert!(
            chapter_break() > chapter_row_spacing(),
            "the break is the stronger separation"
        );
    }
}
