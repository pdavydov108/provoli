//! User interface: window layout and application state.

mod left_view;
mod main_view;

use iced::widget::container::{self, Container};
use iced::widget::image::Handle;
use iced::widget::{Column, Row, column, row};
use iced::{Background, Color, Length};

/// Application state. Document, search and mode state arrive with later tasks.
pub struct App {
    /// The pages shown in the main pane, in document order.
    pages: Vec<PageState>,
    /// The page thumbnails shown in the left pane, in document order.
    thumbnails: Vec<ThumbnailState>,
}

/// A page in the main pane: its pixel height for the layout, and its
/// rendered image once the background render finishes.
pub struct PageState {
    /// The page's height in pixels at the render scale.
    height: u32,
    /// The rendered image; `None` while the background render is running.
    image: Option<Handle>,
}

/// A page thumbnail in the left pane: its pixel size at the thumbnail
/// render scale, and its rendered image once the background render finishes.
pub struct ThumbnailState {
    /// The thumbnail's width in pixels at the thumbnail render scale.
    width: u32,
    /// The thumbnail's height in pixels at the thumbnail render scale.
    height: u32,
    /// The rendered image; `None` while the background render is running.
    image: Option<Handle>,
}

impl App {
    /// Create the app with no pages loaded.
    pub fn new() -> Self {
        Self {
            pages: Vec::new(),
            thumbnails: Vec::new(),
        }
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

    /// Prepare one thumbnail slot per page with its pixel size, no images yet.
    pub fn prepare_thumbnails(&mut self, sizes: &[(u32, u32)]) {
        self.thumbnails = sizes
            .iter()
            .map(|&(width, height)| ThumbnailState {
                width,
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

    /// Store the rendered thumbnail for `index`, if a slot exists there.
    pub fn complete_thumbnail(&mut self, index: usize, image: Handle) {
        if let Some(thumbnail) = self.thumbnails.get_mut(index) {
            thumbnail.image = Some(image);
        }
    }

    /// Whether any rendered page image is currently shown in the main pane.
    /// Test-only for now; the menu will use this to gate items (task 020).
    #[cfg(test)]
    pub(crate) fn has_page(&self) -> bool {
        self.pages.iter().any(|page| page.image.is_some())
    }

    /// Whether any rendered thumbnail is currently shown in the left pane.
    /// Test-only for now.
    #[cfg(test)]
    pub(crate) fn has_thumbnail(&self) -> bool {
        self.thumbnails
            .iter()
            .any(|thumbnail| thumbnail.image.is_some())
    }

    /// Full window layout: menu bar on top, left and main panes below.
    pub fn view(&self) -> Column<'_, iced::Never> {
        column![menu_bar(), panes_row(&self.pages, &self.thumbnails)]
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

/// Horizontal split: narrow left pane with page thumbnails, wider main pane.
fn panes_row(pages: &[PageState], thumbnails: &[ThumbnailState]) -> Row<'static, iced::Never> {
    row![
        left_view::left_view(thumbnails),
        main_view::main_view(pages)
    ]
    .height(Length::Fill)
    .spacing(10)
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

    #[test]
    fn has_thumbnail_tracks_state() {
        let mut app = App::new();
        assert!(!app.has_thumbnail());
        // A pending slot reserves space but is not a shown thumbnail.
        app.prepare_thumbnails(&[(2, 2)]);
        assert!(!app.has_thumbnail());
        app.complete_thumbnail(0, dummy_page());
        assert!(app.has_thumbnail());
    }

    #[test]
    fn complete_thumbnail_ignores_out_of_range() {
        let mut app = App::new();
        app.complete_thumbnail(0, dummy_page());
        assert!(!app.has_thumbnail());
    }
}
