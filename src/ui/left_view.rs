//! The left pane: page thumbnails.

use iced::Length;
use iced::widget::Column;
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::Scrollable;
use iced::widget::space;

use super::{PANE_COLOR, ThumbnailState, pane_style};

/// The left pane: one thumbnail per page as a continuous scrollable
/// column, or an empty placeholder until a document loads.
pub fn left_view(thumbnails: &[ThumbnailState]) -> Container<'static, iced::Never> {
    let thumbnails: Vec<iced::Element<'static, iced::Never>> =
        thumbnails.iter().map(thumbnail_element).collect();
    let column = Column::with_children(thumbnails).spacing(THUMBNAIL_SPACING);
    let scrollable = Scrollable::new(column)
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
fn thumbnail_element(thumbnail: &ThumbnailState) -> iced::Element<'static, iced::Never> {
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

/// Vertical gap between thumbnails in the left pane.
const THUMBNAIL_SPACING: u32 = 10;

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
        let _pane = left_view(&[rendered(2, 2)]);
    }

    #[test]
    fn left_view_with_pending_thumbnail() {
        let _pane = left_view(&[pending(2, 2)]);
    }

    #[test]
    fn left_view_without_thumbnails() {
        let _pane = left_view(&[]);
    }
}
