//! The main pane: the document page area.

use iced::Length;
use iced::widget::Column;
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::{Scrollable, Viewport};
use iced::widget::space;

use super::{PAGE_SPACING, PANE_COLOR, PageState, Pane, pane_style};

/// The main pane: all pages as a continuous scrollable column, or an
/// empty placeholder until a document loads. `on_scroll` reports the
/// user's scroll offset in pixels from the top of the content.
pub fn main_view<'a, M: 'a>(
    pages: &'a [PageState],
    on_scroll: impl Fn(f32) -> M + 'a,
) -> Container<'a, M> {
    let pages: Vec<iced::Element<'a, M>> = pages.iter().map(page_element).collect();
    let column = Column::with_children(pages).spacing(PAGE_SPACING);
    let scrollable = Scrollable::new(column)
        .id(Pane::Main.id())
        .on_scroll(move |viewport: Viewport| on_scroll(viewport.absolute_offset().y))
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
fn page_element<'a, M: 'a>(page: &'a PageState) -> iced::Element<'a, M> {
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
        let pages = [rendered(2)];
        let _pane = main_view(&pages, |_| ());
    }

    #[test]
    fn main_view_with_pending_page() {
        let pages = [pending(2)];
        let _pane = main_view(&pages, |_| ());
    }

    #[test]
    fn main_view_without_pages() {
        let pages: [PageState; 0] = [];
        let _pane = main_view(&pages, |_| ());
    }
}
