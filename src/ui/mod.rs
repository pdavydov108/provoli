//! User interface: window layout and application state.

mod left_view;
mod main_view;

use std::clone::Clone;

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
    /// The page at the top of the panes' viewports. Scrolling either pane
    /// updates it and scrolls the other pane to keep this page in view.
    current_page: usize,
}

/// Which pane the user scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    /// The left pane (page thumbnails).
    Left,
    /// The main pane (document pages).
    Main,
}

impl Pane {
    /// The other pane.
    pub fn other(self) -> Pane {
        match self {
            Pane::Left => Pane::Main,
            Pane::Main => Pane::Left,
        }
    }

    /// The [`Id`](iced::widget::Id) of this pane's scrollable, used to
    /// command a programmatic scroll.
    pub fn id(self) -> iced::widget::Id {
        match self {
            Pane::Left => iced::widget::Id::new("left-pane"),
            Pane::Main => iced::widget::Id::new("main-pane"),
        }
    }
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
            current_page: 0,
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
        self.current_page = 0;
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

    /// The user scrolled `pane` to `offset` pixels from the top of its
    /// content.
    ///
    /// If the page at the top of the viewport changed, remember it and
    /// return the other pane with the offset that puts the same page's top
    /// in view, so the panes stay in sync. The other pane's own scroll
    /// report then names the same page and produces nothing, so the panes
    /// cannot scroll each other in a loop.
    pub fn on_scrolled(&mut self, pane: Pane, offset: f32) -> Option<(Pane, f32)> {
        let page = self.page_at_offset(pane, offset)?;
        if page == self.current_page {
            return None;
        }
        self.current_page = page;
        let other = pane.other();
        let tops = self.page_tops(other);
        let top = tops.get(page)?;
        Some((other, *top))
    }

    /// The user clicked the thumbnail of page `page`.
    ///
    /// Remembers the page and returns the main pane with the offset that
    /// puts the page's top in view. The left pane is not commanded: the
    /// clicked thumbnail is already in its viewport.
    pub fn on_thumbnail_click(&mut self, page: usize) -> Option<(Pane, f32)> {
        let tops = self.page_tops(Pane::Main);
        let top = tops.get(page)?;
        self.current_page = page;
        Some((Pane::Main, *top))
    }

    /// The offset from the top of the content where the top of each page in
    /// `pane` lines up with the top of the viewport.
    pub(crate) fn page_tops(&self, pane: Pane) -> Vec<f32> {
        let spacing = match pane {
            Pane::Main => PAGE_SPACING as f32,
            Pane::Left => THUMBNAIL_SPACING as f32,
        };
        let heights: Box<dyn Iterator<Item = f32>> = match pane {
            Pane::Main => Box::new(self.pages.iter().map(|page| page.height as f32)),
            Pane::Left => Box::new(
                self.thumbnails
                    .iter()
                    .map(|thumbnail| thumbnail.height as f32),
            ),
        };
        let mut tops = Vec::new();
        let mut offset = 0.0;
        for height in heights {
            tops.push(offset);
            offset += height + spacing;
        }
        tops
    }

    /// The page whose top is at or just above `offset` in `pane`, or `None`
    /// while the pane has no pages. A page top within `OFFSET_TOLERANCE`
    /// below `offset` still counts: a commanded scroll can settle a pixel
    /// short of its target.
    pub(crate) fn page_at_offset(&self, pane: Pane, offset: f32) -> Option<usize> {
        self.page_tops(pane)
            .iter()
            .rposition(|&top| top <= offset + OFFSET_TOLERANCE)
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
    /// `on_left_scroll` and `on_main_scroll` report the user's scroll
    /// offset in pixels from the top of the respective pane's content;
    /// `on_left_click` reports the page index of a clicked thumbnail.
    pub fn view<'a, M: 'static + Clone>(
        &'a self,
        on_left_scroll: impl Fn(f32) -> M + 'a,
        on_left_click: impl Fn(usize) -> M + 'a,
        on_main_scroll: impl Fn(f32) -> M + 'a,
    ) -> Column<'a, M> {
        column![
            menu_bar(),
            panes_row(
                &self.thumbnails,
                &self.pages,
                on_left_scroll,
                on_left_click,
                on_main_scroll
            )
        ]
        .width(Length::Fill)
        .height(Length::Fill)
    }
}

/// Top menu bar placeholder; task 020 adds the actual menu.
fn menu_bar<M: 'static>() -> Container<'static, M> {
    Container::new(row![].height(MENU_BAR_HEIGHT))
        .width(Length::Fill)
        .padding(10)
        .style(|_| pane_style(BAR_COLOR))
}

/// Horizontal split: narrow left pane with page thumbnails, wider main pane.
fn panes_row<'a, M: 'a + Clone>(
    thumbnails: &'a [ThumbnailState],
    pages: &'a [PageState],
    on_left_scroll: impl Fn(f32) -> M + 'a,
    on_left_click: impl Fn(usize) -> M + 'a,
    on_main_scroll: impl Fn(f32) -> M + 'a,
) -> Row<'a, M> {
    row![
        left_view::left_view(thumbnails, on_left_scroll, on_left_click),
        main_view::main_view(pages, on_main_scroll)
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
/// Vertical gap between pages in the main pane.
pub(crate) const PAGE_SPACING: u32 = 10;
/// Vertical gap between thumbnails in the left pane.
pub(crate) const THUMBNAIL_SPACING: u32 = 10;
/// How far below its top a page may be and still count as the page at the
/// top of a viewport, when comparing scroll offsets.
const OFFSET_TOLERANCE: f32 = 1.0;

#[cfg(test)]
mod tests {
    use super::{App, Pane};
    use iced::widget::image::Handle;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    #[test]
    fn view_builds_layout() {
        let app = App::new();
        let _element = app.view(|_| (), |_| (), |_| ());
    }

    #[test]
    fn view_with_rendered_pages() {
        let mut app = App::new();
        app.prepare_pages(&[2, 4]);
        app.complete_page(0, dummy_page());
        let _element = app.view(|_| (), |_| (), |_| ());
    }

    #[test]
    fn view_with_pending_pages() {
        let mut app = App::new();
        app.prepare_pages(&[2, 4]);
        let _element = app.view(|_| (), |_| (), |_| ());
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

    /// An app with two pages in both panes: main 100/200 px, left 30/60 px,
    /// so the page tops are [0, 110] in the main pane and [0, 40] in the
    /// left pane (spacing 10).
    fn two_page_app() -> App {
        let mut app = App::new();
        app.prepare_pages(&[100, 200]);
        app.prepare_thumbnails(&[(10, 30), (10, 60)]);
        app
    }

    #[test]
    fn page_tops_accumulate_heights_and_spacing() {
        let app = two_page_app();
        assert_eq!(app.page_tops(Pane::Main), vec![0.0, 110.0]);
        assert_eq!(app.page_tops(Pane::Left), vec![0.0, 40.0]);
    }

    #[test]
    fn page_tops_without_pages() {
        let app = App::new();
        assert!(app.page_tops(Pane::Main).is_empty());
    }

    #[test]
    fn page_at_offset_names_the_top_page() {
        let app = two_page_app();
        assert_eq!(app.page_at_offset(Pane::Main, 0.0), Some(0));
        assert_eq!(app.page_at_offset(Pane::Main, 108.0), Some(0));
        assert_eq!(app.page_at_offset(Pane::Main, 110.0), Some(1));
        assert_eq!(app.page_at_offset(Pane::Main, 999.0), Some(1));
    }

    #[test]
    fn page_at_offset_ignores_subpixel_drift() {
        let app = two_page_app();
        // A commanded scroll can settle up to a pixel short of the target.
        assert_eq!(app.page_at_offset(Pane::Main, 109.0), Some(1));
        assert_eq!(app.page_at_offset(Pane::Main, 109.5), Some(1));
    }

    #[test]
    fn page_at_offset_without_pages() {
        let app = App::new();
        assert_eq!(app.page_at_offset(Pane::Main, 0.0), None);
    }

    #[test]
    fn on_scrolled_main_to_left() {
        let mut app = two_page_app();
        let (pane, offset) = app.on_scrolled(Pane::Main, 150.0).expect("page changed");
        assert_eq!(pane, Pane::Left);
        assert_eq!(offset, 40.0);
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_scrolled_left_to_main() {
        let mut app = two_page_app();
        let (pane, offset) = app.on_scrolled(Pane::Left, 50.0).expect("page changed");
        assert_eq!(pane, Pane::Main);
        assert_eq!(offset, 110.0);
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_scrolled_same_page_does_not_rescroll() {
        let mut app = two_page_app();
        // The main pane moves to page 2; the left pane is commanded to its top.
        assert!(app.on_scrolled(Pane::Main, 150.0).is_some());
        // The left pane lands on page 2 and reports it: no further command.
        assert!(app.on_scrolled(Pane::Left, 40.0).is_none());
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_scrolled_same_page_at_top_does_not_rescroll() {
        let mut app = two_page_app();
        // Both panes start on page 1; scrolling the main pane within it is a no-op.
        assert!(app.on_scrolled(Pane::Main, 50.0).is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_scrolled_without_pages() {
        let mut app = App::new();
        assert!(app.on_scrolled(Pane::Main, 0.0).is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_thumbnail_click_returns_main_page_top() {
        let mut app = two_page_app();
        let (pane, offset) = app.on_thumbnail_click(1).expect("page exists");
        assert_eq!(pane, Pane::Main);
        assert_eq!(offset, 110.0);
        assert_eq!(app.current_page, 1);
    }

    #[test]
    fn on_thumbnail_click_first_page_returns_top() {
        let mut app = two_page_app();
        let (pane, offset) = app.on_thumbnail_click(0).expect("page exists");
        assert_eq!(pane, Pane::Main);
        assert_eq!(offset, 0.0);
    }

    #[test]
    fn on_thumbnail_click_out_of_range_is_a_noop() {
        let mut app = two_page_app();
        assert!(app.on_thumbnail_click(5).is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_thumbnail_click_without_pages() {
        let mut app = App::new();
        assert!(app.on_thumbnail_click(0).is_none());
        assert_eq!(app.current_page, 0);
    }

    #[test]
    fn on_thumbnail_click_after_scroll_keeps_sync_loop_free() {
        let mut app = two_page_app();
        // The user scrolled the main pane to page 2; the left pane was commanded.
        assert!(app.on_scrolled(Pane::Main, 150.0).is_some());
        // Clicking the first thumbnail commands the main pane back to the top.
        let (pane, offset) = app.on_thumbnail_click(0).expect("page exists");
        assert_eq!((pane, offset), (Pane::Main, 0.0));
        assert_eq!(app.current_page, 0);
        // The main pane lands on page 1 and reports it: no further command.
        assert!(app.on_scrolled(Pane::Main, 0.0).is_none());
    }
}
