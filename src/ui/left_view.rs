//! The left pane: page thumbnails or the bookmark list.

use std::clone::Clone;

use iced::Length;
use iced::mouse::Interaction;
use iced::widget::Column;
use iced::widget::MouseArea;
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::{Scrollable, Viewport};
use iced::widget::{row, space, text};

use super::{
    BOOKMARK_SPACING, LeftMode, PANE_COLOR, Pane, THUMBNAIL_SPACING, ThumbnailState, pane_style,
};

/// The fill of a pending thumbnail's loading indicator: the same light
/// fill as the main pane's pending pages (main_view.rs), so the two panes
/// read consistently while a document loads.
const PENDING_THUMBNAIL_COLOR: iced::Color = iced::Color::from_rgb8(0x2f, 0x2f, 0x2f);
/// The color of the pending thumbnail's loading note: the same muted
/// gray as the main pane's note (main_view.rs's
/// `PENDING_PAGE_TEXT_COLOR`), so the two panes read consistently.
const PENDING_THUMBNAIL_TEXT_COLOR: iced::Color = iced::Color::from_rgb8(0x8f, 0x8f, 0x8f);

/// The left pane. In `Pages` mode: one thumbnail per page as a
/// continuous scrollable column. In `Bookmarks` mode: one entry per
/// bookmark — its title and the page it points to, sorted by page, or a
/// "No bookmarks" note while the document has none. Both modes share the
/// same scrollable with the same stable id, so iced keeps its state —
/// including the scroll position, which is clamped only at render time —
/// and toggling back restores the thumbnails where the user left them.
/// `on_scroll` reports the user's scroll offset in pixels from the top
/// of the content, and the pane's viewport height; `on_click` reports the
/// page index of a clicked thumbnail, or the page a clicked bookmark
/// points to.
pub fn left_view<'a, M: 'a + Clone>(
    mode: LeftMode,
    thumbnails: &'a [ThumbnailState],
    bookmarks: &'a [crate::core::bookmarks::Bookmark],
    on_scroll: impl Fn(f32, f32) -> M + 'a,
    on_click: impl Fn(usize) -> M + 'a,
) -> Container<'a, M> {
    let content: iced::Element<'a, M> = match mode {
        LeftMode::Pages => {
            let thumbnails: Vec<iced::Element<'a, M>> = thumbnails
                .iter()
                .enumerate()
                .map(|(index, thumbnail)| thumbnail_element(thumbnail, index + 1, on_click(index)))
                .collect();
            Column::with_children(thumbnails)
                .spacing(THUMBNAIL_SPACING)
                .into()
        }
        LeftMode::Bookmarks => {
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
        .id(Pane::Left.id())
        .on_scroll(move |viewport: Viewport| {
            on_scroll(viewport.absolute_offset().y, viewport.bounds().height)
        })
        .width(Length::Fill)
        .height(Length::Fill);
    Container::new(scrollable)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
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

/// One thumbnail: its image at the rendered pixel size once rendered, or a
/// subtle loading fill with the page's 1-based number (task 058) that
/// reserves its space while the background render runs, so a
/// not-yet-rendered thumbnail is distinguishable from an empty pane. The
/// column centers it horizontally. Clicking it emits `on_press`.
fn thumbnail_element<'a, M: 'a + Clone>(
    thumbnail: &'a ThumbnailState,
    page: usize,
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
            let note = text(format!("Page {page} — loading…"))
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
    MouseArea::new(content)
        .on_press(on_press)
        // A clickable row: show the pointer cursor on hover.
        .interaction(Interaction::Pointer)
        .into()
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
        let _pane = left_view(LeftMode::Pages, &thumbnails, &[], |_, _| (), |_| ());
    }

    #[test]
    fn left_view_with_pending_thumbnail() {
        let thumbnails = [pending(2, 2)];
        let _pane = left_view(LeftMode::Pages, &thumbnails, &[], |_, _| (), |_| ());
    }

    #[test]
    fn left_view_without_thumbnails() {
        let thumbnails: [ThumbnailState; 0] = [];
        let _pane = left_view(LeftMode::Pages, &thumbnails, &[], |_, _| (), |_| ());
    }

    #[test]
    fn left_view_in_bookmark_mode_with_entries() {
        let thumbnails = [rendered(2, 2), rendered(2, 2)];
        let bookmarks = [
            bookmark("Provoli bookmark: one", 0),
            bookmark("Provoli bookmark: two", 1),
        ];
        let _pane = left_view(
            LeftMode::Bookmarks,
            &thumbnails,
            &bookmarks,
            |_, _| (),
            |_| (),
        );
    }

    #[test]
    fn left_view_in_bookmark_mode_without_entries() {
        let thumbnails = [rendered(2, 2)];
        let bookmarks: [Bookmark; 0] = [];
        let _pane = left_view(
            LeftMode::Bookmarks,
            &thumbnails,
            &bookmarks,
            |_, _| (),
            |_| (),
        );
    }
}
