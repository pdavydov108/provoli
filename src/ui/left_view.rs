//! The left pane: the mode tabs row (task 069), and the active mode's
//! content — page thumbnails, the user's bookmarks (a placeholder hint
//! until task 070), or the PDF's outline.

use std::clone::Clone;

use iced::Background;
use iced::Length;
use iced::alignment::Horizontal;
use iced::mouse::Interaction;
use iced::widget::Column;
use iced::widget::MouseArea;
use iced::widget::button::{Button, Style as ButtonStyle};
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::{Scrollable, Viewport};
use iced::widget::{Row, column, row, space, text};

use super::{
    BOOKMARK_SPACING, LeftMode, PANE_COLOR, THUMBNAIL_NUMBER_GAP, THUMBNAIL_NUMBER_HEIGHT,
    THUMBNAIL_SPACING, ThumbnailState, pane_style,
};

/// The fill of a pending thumbnail's loading indicator: the same light
/// fill as the main pane's pending pages (main_view.rs), so the two panes
/// read consistently while a document loads.
const PENDING_THUMBNAIL_COLOR: iced::Color = iced::Color::from_rgb8(0x2f, 0x2f, 0x2f);
/// The color of the pending thumbnail's loading note: the same muted
/// gray as the main pane's note (main_view.rs's
/// `PENDING_PAGE_TEXT_COLOR`), so the two panes read consistently.
const PENDING_THUMBNAIL_TEXT_COLOR: iced::Color = iced::Color::from_rgb8(0x8f, 0x8f, 0x8f);
/// The color of a thumbnail's page number (task 061): the same muted
/// gray as the pending note, so the numbers read as secondary to the
/// thumbnails.
const THUMBNAIL_NUMBER_COLOR: iced::Color = PENDING_THUMBNAIL_TEXT_COLOR;
/// The color of the current page's number (task 061): bright, so the
/// current page's entry stands out from the others.
const CURRENT_THUMBNAIL_NUMBER_COLOR: iced::Color = iced::Color::from_rgb8(0xe0, 0xe0, 0xe0);
/// The fill of the chip behind the current page's number (task 061):
/// brighter than the pane, so the chip reads as a highlight.
const CURRENT_THUMBNAIL_CHIP_COLOR: iced::Color = iced::Color::from_rgb8(0x3a, 0x3a, 0x3a);
/// The height of the mode tabs row (task 069).
const TAB_HEIGHT: f32 = 28.0;
/// The spacing between the mode tabs (task 069).
const TAB_SPACING: f32 = 4.0;
/// The spacing between the tabs row and the pane's content (task 069).
const TAB_CONTENT_SPACING: f32 = 8.0;
/// The mode tabs' glyph size (task 069).
const TAB_GLYPH_SIZE: f32 = 16.0;
/// The fill behind the active mode tab (task 069): the same fill as the
/// chip behind the current page's number (task 061), so the pane's
/// highlights read consistently.
const TAB_ACTIVE_COLOR: iced::Color = CURRENT_THUMBNAIL_CHIP_COLOR;
/// The active mode tab's glyph color (task 069): the same bright color
/// as the current page's number.
const TAB_ACTIVE_TEXT_COLOR: iced::Color = CURRENT_THUMBNAIL_NUMBER_COLOR;

/// The [`Id`](iced::widget::Id) of the chip behind the current page's
/// number (task 061), used to find the highlight in the tests.
pub fn current_thumbnail_number_id() -> iced::widget::Id {
    iced::widget::Id::new("current-thumbnail-number")
}

/// The left pane: the mode tabs row (task 069), and the active mode's
/// content in its own scrollable. In `Pages` mode: one thumbnail per
/// page as a continuous scrollable column, each with its 1-based page
/// number under it — the current page's number bright, on a chip
/// (task 061). In `Outline` mode: one entry per outline bookmark — its
/// title and the page it points to, sorted by page, or a "No bookmarks"
/// note while the document has none. In `Bookmarks` mode: a placeholder
/// hint (task 070 fills it with the user's own bookmarks).
///
/// Each mode's scrollable carries its mode's stable id, and each mode
/// remembers its own scroll position (the app's `left_offsets`, task
/// 069): a switch to a mode commands its scrollable to the offset the
/// mode last reported. `on_scroll` reports the user's scroll offset in
/// pixels from the top of the content, and the pane's viewport height;
/// `on_click` reports the page index of a clicked thumbnail, or the page
/// a clicked outline entry points to; `on_mode_select` reports the
/// pressed tab's mode.
pub fn left_view<'a, M: 'a + Clone>(
    mode: LeftMode,
    thumbnails: &'a [ThumbnailState],
    bookmarks: &'a [crate::core::bookmarks::Bookmark],
    current_page: usize,
    on_scroll: impl Fn(f32, f32) -> M + 'a,
    on_click: impl Fn(usize) -> M + 'a,
    on_mode_select: impl Fn(LeftMode) -> M + 'a,
) -> Container<'a, M> {
    let content: iced::Element<'a, M> = match mode {
        LeftMode::Pages => {
            let thumbnails: Vec<iced::Element<'a, M>> = thumbnails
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
        // Task 070 fills this with the user's own bookmarks.
        LeftMode::Bookmarks => text("No bookmarks yet").into(),
        LeftMode::Outline => {
            let entries: Vec<iced::Element<'a, M>> = if bookmarks.is_empty() {
                vec![text("No bookmarks").into()]
            } else {
                bookmarks
                    .iter()
                    .map(|bookmark| bookmark_entry(bookmark, on_click(bookmark.page)))
                    .collect()
            };
            Column::with_children(entries)
                .spacing(BOOKMARK_SPACING)
                .into()
        }
    };
    let scrollable = Scrollable::new(content)
        .id(mode.id())
        .on_scroll(move |viewport: Viewport| {
            on_scroll(viewport.absolute_offset().y, viewport.bounds().height)
        })
        .width(Length::Fill)
        .height(Length::Fill);
    Container::new(
        column![mode_tabs(mode, on_mode_select), scrollable,]
            .spacing(TAB_CONTENT_SPACING)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(10)
    .style(|_| pane_style(PANE_COLOR))
}

/// The mode tabs row (task 069): one tab per mode, in `LeftMode`'s
/// order — the tabs' glyphs name what they show. A press emits the
/// tab's mode; the active tab's fill marks the current mode.
fn mode_tabs<'a, M: 'a + Clone>(
    mode: LeftMode,
    on_mode_select: impl Fn(LeftMode) -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(mode_tab(
            LeftMode::Pages,
            mode == LeftMode::Pages,
            on_mode_select(LeftMode::Pages),
        ))
        .push(mode_tab(
            LeftMode::Bookmarks,
            mode == LeftMode::Bookmarks,
            on_mode_select(LeftMode::Bookmarks),
        ))
        .push(mode_tab(
            LeftMode::Outline,
            mode == LeftMode::Outline,
            on_mode_select(LeftMode::Outline),
        ))
        .spacing(TAB_SPACING)
        .height(Length::Fixed(TAB_HEIGHT))
}

/// One mode tab: its mode's glyph on a fill-width button, emitting the
/// mode on press. The active tab gets the pane's highlight fill and
/// bright glyph, so the current mode stands out from the others.
fn mode_tab<'a, M: 'a + Clone>(mode: LeftMode, active: bool, on_press: M) -> Button<'a, M> {
    let glyph = text(tab_glyph(mode)).size(TAB_GLYPH_SIZE);
    Button::new(glyph)
        .on_press(on_press)
        .width(Length::Fill)
        .style(move |_, _| tab_style(active))
}

/// The glyph of the mode `tab` shows.
fn tab_glyph(tab: LeftMode) -> &'static str {
    match tab {
        LeftMode::Pages => "▦",
        LeftMode::Bookmarks => "★",
        LeftMode::Outline => "☰",
    }
}

/// A mode tab's style: the active tab's highlight, else the button's
/// default.
fn tab_style(active: bool) -> ButtonStyle {
    if active {
        ButtonStyle {
            background: Some(Background::Color(TAB_ACTIVE_COLOR)),
            text_color: TAB_ACTIVE_TEXT_COLOR,
            ..ButtonStyle::default()
        }
    } else {
        ButtonStyle::default()
    }
}

/// One bookmark entry: its title on the left, and the page it points to,
/// right-aligned, as a 1-based number (the core's pages are 0-based).
/// Clicking it emits `on_press` (the page to navigate to).
fn bookmark_entry<'a, M: 'a + Clone>(
    bookmark: &'a crate::core::bookmarks::Bookmark,
    on_press: M,
) -> iced::Element<'a, M> {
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
) -> iced::Element<'a, M> {
    let width = Length::Fixed(thumbnail.width as f32);
    let height = Length::Fixed(thumbnail.height as f32);
    let content: iced::Element<'a, M> = match &thumbnail.image {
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
                .color(PENDING_THUMBNAIL_TEXT_COLOR);
            Container::new(note)
                .width(width)
                .height(height)
                .center_x(width)
                .center_y(height)
                .style(|_| pane_style(PENDING_THUMBNAIL_COLOR))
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
fn page_number_element<'a, M: 'a + Clone>(number: usize, is_current: bool) -> iced::Element<'a, M> {
    let number_text = text(format!("{number}"))
        .size(11)
        .height(THUMBNAIL_NUMBER_HEIGHT)
        .color(if is_current {
            CURRENT_THUMBNAIL_NUMBER_COLOR
        } else {
            THUMBNAIL_NUMBER_COLOR
        });
    if is_current {
        Container::new(number_text)
            .id(current_thumbnail_number_id())
            .style(|_| pane_style(CURRENT_THUMBNAIL_CHIP_COLOR))
            .into()
    } else {
        number_text.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::image::Handle;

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
            0,
            |_, _| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn left_view_with_pending_thumbnail() {
        let thumbnails = [pending(2, 2)];
        let _pane = left_view(
            LeftMode::Pages,
            &thumbnails,
            &[],
            0,
            |_, _| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn left_view_without_thumbnails() {
        let thumbnails: [ThumbnailState; 0] = [];
        let _pane = left_view(
            LeftMode::Pages,
            &thumbnails,
            &[],
            0,
            |_, _| (),
            |_| (),
            |_| (),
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
            2,
            |_, _| (),
            |_| (),
            |_| (),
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
            0,
            |_, _| (),
            |_| (),
            |_| (),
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
            0,
            |_, _| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn left_view_in_bookmarks_mode_shows_the_placeholder() {
        // Task 070 fills this mode with the user's own bookmarks.
        let thumbnails = [rendered(2, 2)];
        let _pane = left_view(
            LeftMode::Bookmarks,
            &thumbnails,
            &[],
            0,
            |_, _| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn mode_tabs_build_in_every_mode() {
        for mode in [LeftMode::Pages, LeftMode::Bookmarks, LeftMode::Outline] {
            let _tabs = mode_tabs(mode, |_| ());
        }
    }

    #[test]
    fn tab_glyphs_are_distinct() {
        // The tabs are found by their glyph in the tests: the three
        // modes must name three different glyphs.
        let pages = tab_glyph(LeftMode::Pages);
        let bookmarks = tab_glyph(LeftMode::Bookmarks);
        let outline = tab_glyph(LeftMode::Outline);
        assert_ne!(pages, bookmarks);
        assert_ne!(pages, outline);
        assert_ne!(bookmarks, outline);
    }

    #[test]
    fn current_thumbnail_number_id_is_stable() {
        // The tests find the highlight by this exact id: repeated calls
        // must return the same id.
        assert_eq!(current_thumbnail_number_id(), current_thumbnail_number_id());
    }
}
