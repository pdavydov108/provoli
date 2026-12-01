//! The left pane: page thumbnails or the bookmark list placeholder.

use std::clone::Clone;

use iced::Length;
use iced::widget::Column;
use iced::widget::MouseArea;
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::{Scrollable, Viewport};
use iced::widget::space;

use super::{LeftMode, PANE_COLOR, Pane, THUMBNAIL_SPACING, ThumbnailState, pane_style};

/// The left pane. In `Pages` mode: one thumbnail per page as a
/// continuous scrollable column. In `Bookmarks` mode: an empty
/// placeholder until task 017 lists the bookmarks. Both modes share the
/// same scrollable with the same stable id, so iced keeps its state —
/// including the scroll position, which is clamped only at render time —
/// and toggling back restores the thumbnails where the user left them.
/// `on_scroll` reports the user's scroll offset in pixels from the top
/// of the content; `on_click` reports the page index of a clicked
/// thumbnail.
pub fn left_view<'a, M: 'a + Clone>(
    mode: LeftMode,
    thumbnails: &'a [ThumbnailState],
    on_scroll: impl Fn(f32) -> M + 'a,
    on_click: impl Fn(usize) -> M + 'a,
) -> Container<'a, M> {
    let content: iced::Element<'a, M> = match mode {
        LeftMode::Pages => {
            let thumbnails: Vec<iced::Element<'a, M>> = thumbnails
                .iter()
                .enumerate()
                .map(|(index, thumbnail)| thumbnail_element(thumbnail, on_click(index)))
                .collect();
            Column::with_children(thumbnails)
                .spacing(THUMBNAIL_SPACING)
                .into()
        }
        // Task 017 replaces this with the bookmark list.
        LeftMode::Bookmarks => space().into(),
    };
    let scrollable = Scrollable::new(content)
        .id(Pane::Left.id())
        .on_scroll(move |viewport: Viewport| on_scroll(viewport.absolute_offset().y))
        .width(Length::Fill)
        .height(Length::Fill);
    Container::new(scrollable)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
}

/// One thumbnail: its image at the rendered pixel size once rendered, or a
/// placeholder that reserves its space while the background render runs.
/// The column centers it horizontally. Clicking it emits `on_press`.
fn thumbnail_element<'a, M: 'a + Clone>(
    thumbnail: &'a ThumbnailState,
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
        None => space().width(width).height(height).into(),
    };
    MouseArea::new(content).on_press(on_press).into()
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

    #[test]
    fn left_view_with_rendered_thumbnail() {
        let thumbnails = [rendered(2, 2)];
        let _pane = left_view(LeftMode::Pages, &thumbnails, |_| (), |_| ());
    }

    #[test]
    fn left_view_with_pending_thumbnail() {
        let thumbnails = [pending(2, 2)];
        let _pane = left_view(LeftMode::Pages, &thumbnails, |_| (), |_| ());
    }

    #[test]
    fn left_view_without_thumbnails() {
        let thumbnails: [ThumbnailState; 0] = [];
        let _pane = left_view(LeftMode::Pages, &thumbnails, |_| (), |_| ());
    }

    #[test]
    fn left_view_in_bookmark_mode() {
        let thumbnails = [rendered(2, 2), rendered(2, 2)];
        let _pane = left_view(LeftMode::Bookmarks, &thumbnails, |_| (), |_| ());
    }
}
