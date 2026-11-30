//! The main pane: the document page area.

use iced::Length;
use iced::widget::Column;
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::Scrollable;
use iced::widget::space;

use super::{PANE_COLOR, PageState, pane_style};

/// The main pane: all pages as a continuous scrollable column, or an
/// empty placeholder until a document loads.
pub fn main_view(pages: &[PageState]) -> Container<'static, iced::Never> {
    let pages: Vec<iced::Element<'static, iced::Never>> = pages.iter().map(page_element).collect();
    let column = Column::with_children(pages).spacing(PAGE_SPACING);
    let scrollable = Scrollable::new(column)
        .width(Length::Fill)
        .height(Length::Fill);
    Container::new(scrollable)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
}

/// One page: its image once rendered, or a placeholder that reserves the
/// page's space while the background render is running.
fn page_element(page: &PageState) -> iced::Element<'static, iced::Never> {
    let height = Length::Fixed(page.height as f32);
    match &page.image {
        Some(image) => {
            // Ref-counted clone: cheap, and the widget takes ownership.
            let image: Image = Image::new(image.clone()).width(Length::Fill).height(height);
            image.into()
        }
        None => space().width(Length::Fill).height(height).into(),
    }
}

/// Vertical gap between pages in the main pane.
const PAGE_SPACING: u32 = 10;

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::image::Handle;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn rendered(height: u32) -> PageState {
        PageState {
            height,
            image: Some(dummy_page()),
        }
    }

    fn pending(height: u32) -> PageState {
        PageState {
            height,
            image: None,
        }
    }

    #[test]
    fn main_view_with_rendered_page() {
        let _pane = main_view(&[rendered(2)]);
    }

    #[test]
    fn main_view_with_pending_page() {
        let _pane = main_view(&[pending(2)]);
    }

    #[test]
    fn main_view_without_pages() {
        let _pane = main_view(&[]);
    }
}
