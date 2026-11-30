//! The left pane: page thumbnails.

use iced::Length;
use iced::widget::Column;
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::{Scrollable, Viewport};
use iced::widget::space;

use super::{PANE_COLOR, Pane, THUMBNAIL_SPACING, ThumbnailState, pane_style};

/// The left pane: one thumbnail per page as a continuous scrollable
/// column, or an empty placeholder until a document loads. `on_scroll`
/// reports the user's scroll offset in pixels from the top of the content.
pub fn left_view<'a, M: 'a>(
    thumbnails: &'a [ThumbnailState],
    on_scroll: impl Fn(f32) -> M + 'a,
) -> Container<'a, M> {
    let thumbnails: Vec<iced::Element<'a, M>> = thumbnails.iter().map(thumbnail_element).collect();
    let column = Column::with_children(thumbnails).spacing(THUMBNAIL_SPACING);
    let scrollable = Scrollable::new(column)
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
/// The column centers it horizontally.
fn thumbnail_element<'a, M: 'a>(thumbnail: &'a ThumbnailState) -> iced::Element<'a, M> {
    let width = Length::Fixed(thumbnail.width as f32);
    let height = Length::Fixed(thumbnail.height as f32);
    match &thumbnail.image {
        Some(image) => {
            // Ref-counted clone: cheap, and the widget takes ownership.
            let image: Image = Image::new(image.clone()).width(width).height(height);
            image.into()
        }
        None => space().width(width).height(height).into(),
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

    #[test]
    fn left_view_with_rendered_thumbnail() {
        let thumbnails = [rendered(2, 2)];
        let _pane = left_view(&thumbnails, |_| ());
    }

    #[test]
    fn left_view_with_pending_thumbnail() {
        let thumbnails = [pending(2, 2)];
        let _pane = left_view(&thumbnails, |_| ());
    }

    #[test]
    fn left_view_without_thumbnails() {
        let thumbnails: [ThumbnailState; 0] = [];
        let _pane = left_view(&thumbnails, |_| ());
    }
}
