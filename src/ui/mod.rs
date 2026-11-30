//! User interface: window layout and application state.

mod main_view;

use iced::widget::container::{self, Container};
use iced::widget::image::Handle;
use iced::widget::{Column, Row, column, row};
use iced::{Background, Color, Length};

/// Application state. Document, search and mode state arrive with later tasks.
pub struct App {
    /// The pages shown in the main pane, in document order.
    pages: Vec<PageState>,
}

/// A page in the main pane: its pixel height for the layout, and its
/// rendered image once the background render finishes.
pub struct PageState {
    /// The page's height in pixels at the render scale.
    height: u32,
    /// The rendered image; `None` while the background render is running.
    image: Option<Handle>,
}

impl App {
    /// Create the app with no pages loaded.
    pub fn new() -> Self {
        Self { pages: Vec::new() }
    }

    /// Prepare one slot per page with its pixel height, no images yet.
    pub fn prepare_pages(&mut self, heights: &[u32]) {
        self.pages = heights
            .iter()
            .map(|&height| PageState {
                height,
                image: None,
            })
            .collect();
    }

    /// Store the rendered image for `index`, if a slot exists there.
    pub fn complete_page(&mut self, index: usize, image: Handle) {
        if let Some(page) = self.pages.get_mut(index) {
            page.image = Some(image);
        }
    }

    /// Whether any rendered page image is currently shown in the main pane.
    /// Test-only for now; the menu will use this to gate items (task 020).
    #[cfg(test)]
    pub(crate) fn has_page(&self) -> bool {
        self.pages.iter().any(|page| page.image.is_some())
    }

    /// Full window layout: menu bar on top, left and main panes below.
    pub fn view(&self) -> Column<'_, iced::Never> {
        column![menu_bar(), panes_row(&self.pages)]
            .width(Length::Fill)
            .height(Length::Fill)
    }
}

/// Top menu bar placeholder; task 020 adds the actual menu.
fn menu_bar() -> Container<'static, iced::Never> {
    Container::new(row![].height(MENU_BAR_HEIGHT))
        .width(Length::Fill)
        .padding(10)
        .style(|_| pane_style(BAR_COLOR))
}

/// Horizontal split: narrow left pane, wider main pane.
fn panes_row(pages: &[PageState]) -> Row<'static, iced::Never> {
    row![left_pane(), main_view::main_view(pages)]
        .height(Length::Fill)
        .spacing(10)
}

/// Left pane placeholder; task 007 adds page thumbnails.
fn left_pane() -> Container<'static, iced::Never> {
    pane(Length::FillPortion(1))
}

fn pane(width: Length) -> Container<'static, iced::Never> {
    Container::new(Column::new())
        .width(width)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
}

pub(crate) fn pane_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

const MENU_BAR_HEIGHT: Length = Length::Fixed(40.0);
const BAR_COLOR: Color = Color::from_rgb8(0x2e, 0x2e, 0x2e);
/// Background color of the side and main panes.
pub(crate) const PANE_COLOR: Color = Color::from_rgb8(0x24, 0x24, 0x24);

#[cfg(test)]
mod tests {
    use super::App;
    use iced::widget::image::Handle;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    #[test]
    fn view_builds_layout() {
        let app = App::new();
        let _element = app.view();
    }

    #[test]
    fn view_with_rendered_pages() {
        let mut app = App::new();
        app.prepare_pages(&[2, 4]);
        app.complete_page(0, dummy_page());
        let _element = app.view();
    }

    #[test]
    fn view_with_pending_pages() {
        let mut app = App::new();
        app.prepare_pages(&[2, 4]);
        let _element = app.view();
    }

    #[test]
    fn has_page_tracks_state() {
        let mut app = App::new();
        assert!(!app.has_page());
        // A pending slot reserves space but is not a shown page.
        app.prepare_pages(&[2]);
        assert!(!app.has_page());
        app.complete_page(0, dummy_page());
        assert!(app.has_page());
    }

    #[test]
    fn complete_page_ignores_out_of_range() {
        let mut app = App::new();
        app.complete_page(0, dummy_page());
        assert!(!app.has_page());
    }
}
