//! The main pane: the document page area.

use iced::Length;
use iced::widget::Column;
use iced::widget::container::Container;
use iced::widget::image::{Handle, Image};

use super::{PANE_COLOR, pane_style};

/// The main pane: shows the page image, or an empty placeholder until one loads.
pub fn main_view(page: Option<&Handle>) -> Container<'static, iced::Never> {
    let content: iced::Element<'static, iced::Never> = match page {
        Some(handle) => {
            // Ref-counted clone: cheap, and the widget takes ownership.
            let image: Image = Image::new(handle.clone())
                .width(Length::Fill)
                .height(Length::Fill);
            image.into()
        }
        None => Column::new().into(),
    };
    Container::new(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    #[test]
    fn main_view_with_page() {
        let page = dummy_page();
        let _pane = main_view(Some(&page));
    }

    #[test]
    fn main_view_without_page() {
        let _pane = main_view(None);
    }
}
