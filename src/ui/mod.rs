//! User interface: window layout and application state.

mod left_view;
mod main_view;
mod menu_bar;

pub use menu_bar::search_field_id;

use std::clone::Clone;
use std::sync::Arc;

use iced::widget::container;
use iced::widget::image::Handle;
use iced::widget::{Column, Row, column, row};
use iced::{Background, Color, Length};

/// Application state.
pub struct App {
    /// The pages shown in the main pane, in document order.
    pages: Vec<PageState>,
    /// The page thumbnails shown in the left pane, in document order.
    thumbnails: Vec<ThumbnailState>,
    /// The page at the top of the panes' viewports. Scrolling either pane
    /// updates it and scrolls the other pane to keep this page in view.
    current_page: usize,
    /// What the left pane shows: page previews or bookmarks.
    left_mode: LeftMode,
    /// The open document, kept for text search and bookmarks. `None`
    /// while none is loaded; the background render task holds the other
    /// `Arc`.
    document: Option<Arc<crate::core::open::Document>>,
    /// The document's bookmarks, sorted by page; empty while no document
    /// is loaded or extraction failed.
    bookmarks: Vec<crate::core::bookmarks::Bookmark>,
    /// The search field's state.
    search: SearchState,
}

/// Which direction to step through the search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchStep {
    /// The previous match (wraps to the last from the first).
    Previous,
    /// The next match (wraps to the first from the last).
    Next,
}

/// The search field's state: open or closed, the query, and its matches.
///
/// The default is the field closed, with no query and no matches.
#[derive(Default)]
pub struct SearchState {
    /// Whether the search field is open.
    open: bool,
    /// The text in the search field.
    query: String,
    /// Matches for `query`, in document order.
    matches: Vec<crate::core::search::Match>,
    /// Index into `matches` of the result the user is on.
    current: usize,
}

impl SearchState {
    /// Open the field, or close it. Closing discards the query and the
    /// matches: a closed search holds no results.
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open = true;
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.matches.clear();
        self.current = 0;
    }

    /// Replace the query and re-run the core search over `document`. An
    /// empty query or a missing document holds no results; a search
    /// error is logged and holds no results.
    pub fn set_query(&mut self, query: &str, document: Option<&crate::core::open::Document>) {
        self.query = query.to_string();
        self.matches.clear();
        self.current = 0;
        let Some(document) = document else {
            return;
        };
        if query.is_empty() {
            return;
        }
        match crate::core::search::search(document, query) {
            Ok(matches) => self.matches = matches,
            Err(e) => tracing::error!(%e, "text search failed"),
        }
    }

    /// Whether the field is open.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The field's text.
    pub fn query(&self) -> &str {
        &self.query
    }

    /// All matches for the query, in document order. Empty while the field
    /// is closed or the query has no results.
    pub fn matches(&self) -> &[crate::core::search::Match] {
        &self.matches
    }

    /// Step `current` to the next or previous match, wrapping around at
    /// the ends. A no-op while there are no matches.
    pub fn step(&mut self, next: bool) {
        let count = self.matches.len();
        if count == 0 {
            return;
        }
        self.current = if next {
            (self.current + 1) % count
        } else if self.current == 0 {
            count - 1
        } else {
            self.current - 1
        };
    }

    /// The match the user is on.
    pub fn current_match(&self) -> Option<&crate::core::search::Match> {
        if !self.open || self.matches.is_empty() {
            return None;
        }
        self.matches.get(self.current)
    }

    /// The (1-based) position of the current match and the total number
    /// of matches; `None` while the field is closed or has no matches.
    pub fn current_position(&self) -> Option<(usize, usize)> {
        if !self.open || self.matches.is_empty() {
            return None;
        }
        Some((self.current + 1, self.matches.len()))
    }
}

/// What the left pane shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LeftMode {
    /// Page previews (the default on startup).
    #[default]
    Pages,
    /// The bookmark list.
    Bookmarks,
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

/// A page in the main pane: its pixel size for the layout and the search
/// highlights, and its rendered image once the background render finishes.
pub struct PageState {
    /// The page's width in pixels at the render scale.
    width: u32,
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
    /// Create the app with no pages loaded and no document.
    pub fn new() -> Self {
        Self {
            pages: Vec::new(),
            thumbnails: Vec::new(),
            current_page: 0,
            left_mode: LeftMode::default(),
            document: None,
            bookmarks: Vec::new(),
            search: SearchState::default(),
        }
    }

    /// Store the open document, for text search and bookmarks. A new
    /// document invalidates any previous results, so the search state is
    /// reset to its default and the bookmarks are re-extracted: no result
    /// state can span two documents. An extraction error is logged and
    /// holds no bookmarks.
    pub fn set_document(&mut self, document: Arc<crate::core::open::Document>) {
        self.bookmarks = match crate::core::bookmarks::bookmarks(&document) {
            Ok(bookmarks) => bookmarks,
            Err(e) => {
                tracing::error!(%e, "bookmark extraction failed");
                Vec::new()
            }
        };
        self.document = Some(document);
        self.search = SearchState::default();
    }

    /// Open or close the search field.
    pub fn toggle_search(&mut self) {
        self.search.toggle();
    }

    /// The text the user typed into the search field; re-runs the search.
    pub fn on_query(&mut self, query: &str) {
        self.search.set_query(query, self.document.as_deref());
    }

    /// The user stepped through the search results.
    ///
    /// Moves the current result with wrap-around and returns the offsets
    /// that put the containing page's top in view in the main pane and in
    /// the left pane, so both panes land on that page. The page is
    /// remembered, so 008's scroll-sync dedupe continues from it. `None`
    /// while the search is closed or holds no matches.
    pub fn on_search_step(&mut self, next: bool) -> Option<(f32, f32)> {
        if !self.search.is_open() {
            return None;
        }
        self.search.step(next);
        let match_ = self.search.current_match()?;
        let page = match_.page;
        let main_tops = self.page_tops(Pane::Main);
        let left_tops = self.page_tops(Pane::Left);
        let main_top = main_tops.get(page)?;
        let left_top = left_tops.get(page)?;
        self.current_page = page;
        Some((*main_top, *left_top))
    }

    /// The search state, for the menu bar's view and tests.
    pub fn search(&self) -> &SearchState {
        &self.search
    }

    /// The document's bookmarks, sorted by page.
    pub fn bookmarks(&self) -> &[crate::core::bookmarks::Bookmark] {
        &self.bookmarks
    }

    /// What the left pane shows.
    pub fn left_mode(&self) -> LeftMode {
        self.left_mode
    }

    /// Switch the left pane between page previews and bookmarks.
    pub fn toggle_left_mode(&mut self) {
        self.left_mode = match self.left_mode {
            LeftMode::Pages => LeftMode::Bookmarks,
            LeftMode::Bookmarks => LeftMode::Pages,
        };
    }

    /// Prepare one slot per page with its pixel size, no images yet.
    pub fn prepare_pages(&mut self, sizes: &[(u32, u32)]) {
        self.pages = sizes
            .iter()
            .map(|&(width, height)| PageState {
                width,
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
    ///
    /// In `Bookmarks` mode the left scrollable holds the bookmark list,
    /// whose offset has no page meaning: left-pane reports are ignored,
    /// and main-pane reports remember their top page (task 019 recenters
    /// the previews on it) without commanding the left pane.
    pub fn on_scrolled(&mut self, pane: Pane, offset: f32) -> Option<(Pane, f32)> {
        if pane == Pane::Left && self.left_mode == LeftMode::Bookmarks {
            return None;
        }
        let page = self.page_at_offset(pane, offset)?;
        if page == self.current_page {
            return None;
        }
        self.current_page = page;
        if pane == Pane::Main && self.left_mode == LeftMode::Bookmarks {
            return None;
        }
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
    /// `on_left_click` reports the page index of a clicked thumbnail, or
    /// the page a clicked bookmark points to;
    /// `on_search_toggle` reports the search open/close buttons;
    /// `on_search_input` reports the search field's text on every change;
    /// `on_search_step` reports the search next/previous buttons;
    /// `on_left_mode_toggle` reports the left pane's mode toggle button.
    // One closure per interactive widget; bundling them would hide the
    // wiring behind a struct the rest of the crate would not use.
    #[allow(
        clippy::too_many_arguments,
        reason = "one closure per interactive widget"
    )]
    pub fn view<'a, M: 'static + Clone>(
        &'a self,
        on_left_scroll: impl Fn(f32) -> M + 'a,
        on_left_click: impl Fn(usize) -> M + 'a,
        on_main_scroll: impl Fn(f32) -> M + 'a,
        on_search_toggle: impl Fn() -> M + 'a,
        on_search_input: impl Fn(String) -> M + 'a,
        on_search_step: impl Fn(SearchStep) -> M + 'a,
        on_left_mode_toggle: impl Fn() -> M + 'a,
    ) -> Column<'a, M> {
        column![
            menu_bar::menu_bar(
                self,
                on_left_mode_toggle,
                on_search_toggle,
                on_search_input,
                on_search_step
            ),
            panes_row(
                self.left_mode,
                &self.thumbnails,
                self.bookmarks(),
                &self.pages,
                self.search.matches(),
                on_left_scroll,
                on_left_click,
                on_main_scroll
            )
        ]
        .width(Length::Fill)
        .height(Length::Fill)
    }
}

/// Horizontal split: narrow left pane (page previews or the bookmark
/// list, per `mode`), wider main pane. `matches` are the active search's
/// results, highlighted in the main pane.
// The panes' state slices plus one closure per interactive widget; a
// parameter struct would hide the wiring this function exists to show.
#[allow(
    clippy::too_many_arguments,
    reason = "pane state slices plus one closure per interactive widget"
)]
fn panes_row<'a, M: 'a + Clone>(
    mode: LeftMode,
    thumbnails: &'a [ThumbnailState],
    bookmarks: &'a [crate::core::bookmarks::Bookmark],
    pages: &'a [PageState],
    matches: &'a [crate::core::search::Match],
    on_left_scroll: impl Fn(f32) -> M + 'a,
    on_left_click: impl Fn(usize) -> M + 'a,
    on_main_scroll: impl Fn(f32) -> M + 'a,
) -> Row<'a, M> {
    row![
        left_view::left_view(mode, thumbnails, bookmarks, on_left_scroll, on_left_click),
        main_view::main_view(pages, matches, on_main_scroll)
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

/// Background color of the side and main panes.
pub(crate) const PANE_COLOR: Color = Color::from_rgb8(0x24, 0x24, 0x24);
/// The render scale of the main pane's pages (1.0 = 72 dpi); shared by
/// main.rs's render task and the search highlight math.
pub(crate) const PAGE_SCALE: f32 = 2.0;
/// Vertical gap between pages in the main pane.
pub(crate) const PAGE_SPACING: u32 = 10;
/// Vertical gap between thumbnails in the left pane.
pub(crate) const THUMBNAIL_SPACING: u32 = 10;
/// Vertical gap between entries in the left pane's bookmark list.
pub(crate) const BOOKMARK_SPACING: u32 = 4;
/// How far below its top a page may be and still count as the page at the
/// top of a viewport, when comparing scroll offsets.
const OFFSET_TOLERANCE: f32 = 1.0;

#[cfg(test)]
mod tests {
    use super::{App, LeftMode, PAGE_SPACING, Pane, SearchState, THUMBNAIL_SPACING};
    use std::path::Path;
    use std::sync::Arc;

    use iced::widget::image::Handle;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    /// An open search state over the fixture document, with `query`
    /// already run.
    fn fixture_search_state(query: &str) -> Result<SearchState, crate::core::open::OpenError> {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sample.pdf"
        ));
        let document = crate::core::open::open_document(path)?;
        let mut state = SearchState::default();
        state.toggle();
        state.set_query(query, Some(&document));
        Ok(state)
    }

    /// An app with the bookmarks fixture loaded, for the bookmark tests.
    fn bookmarks_app() -> Result<App, crate::core::open::OpenError> {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/bookmarks.pdf"
        ));
        let mut app = App::new();
        app.set_document(Arc::new(crate::core::open::open_document(path)?));
        Ok(app)
    }

    /// An app with the fixture document loaded, for the search tests.
    fn search_app() -> Result<App, crate::core::open::OpenError> {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sample.pdf"
        ));
        let mut app = App::new();
        app.set_document(Arc::new(crate::core::open::open_document(path)?));
        Ok(app)
    }

    #[test]
    fn view_builds_layout() {
        let app = App::new();
        let _element = app.view(|_| (), |_| (), |_| (), || (), |_| (), |_| (), || ());
    }

    #[test]
    fn view_with_rendered_pages() {
        let mut app = App::new();
        app.prepare_pages(&[(2, 2), (4, 4)]);
        app.complete_page(0, dummy_page());
        let _element = app.view(|_| (), |_| (), |_| (), || (), |_| (), |_| (), || ());
    }

    #[test]
    fn view_with_pending_pages() {
        let mut app = App::new();
        app.prepare_pages(&[(2, 2), (4, 4)]);
        let _element = app.view(|_| (), |_| (), |_| (), || (), |_| (), |_| (), || ());
    }

    #[test]
    fn view_builds_layout_with_search_open() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        app.on_query("Provoli fixture");
        let _element = app.view(|_| (), |_| (), |_| (), || (), |_| (), |_| (), || ());
        Ok(())
    }

    #[test]
    fn view_builds_layout_in_bookmark_mode() {
        let mut app = App::new();
        app.prepare_pages(&[(2, 2), (4, 4)]);
        app.prepare_thumbnails(&[(2, 2), (4, 4)]);
        app.toggle_left_mode();
        let _element = app.view(|_| (), |_| (), |_| (), || (), |_| (), |_| (), || ());
    }

    #[test]
    fn view_builds_layout_in_bookmark_mode_with_bookmarks()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = bookmarks_app()?;
        app.toggle_left_mode();
        let _element = app.view(|_| (), |_| (), |_| (), || (), |_| (), |_| (), || ());
        Ok(())
    }

    #[test]
    fn set_document_populates_bookmarks() -> Result<(), crate::core::open::OpenError> {
        let app = bookmarks_app()?;

        let pairs: Vec<(&str, usize)> = app
            .bookmarks()
            .iter()
            .map(|bookmark| (bookmark.title.as_str(), bookmark.page))
            .collect();
        assert_eq!(
            pairs,
            vec![
                ("Provoli bookmark: one", 0),
                ("Provoli bookmark: intro", 0),
                ("Provoli bookmark: two", 1),
            ]
        );
        Ok(())
    }

    #[test]
    fn set_document_without_bookmarks_holds_an_empty_list()
    -> Result<(), crate::core::open::OpenError> {
        // sample.pdf has no outlines: an empty list, not a panic.
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sample.pdf"
        ));
        let mut app = App::new();
        app.set_document(Arc::new(crate::core::open::open_document(path)?));

        assert!(app.bookmarks().is_empty());
        Ok(())
    }

    #[test]
    fn search_closed_by_default() {
        let app = App::new();
        assert!(!app.search().is_open());
        assert_eq!(app.search().current_position(), None);
        assert!(app.search().current_match().is_none());
    }

    #[test]
    fn left_mode_defaults_to_pages() {
        let app = App::new();
        assert_eq!(app.left_mode(), LeftMode::Pages);
    }

    #[test]
    fn toggle_left_mode_flips_between_modes() {
        let mut app = App::new();
        app.toggle_left_mode();
        assert_eq!(app.left_mode(), LeftMode::Bookmarks);
        app.toggle_left_mode();
        assert_eq!(app.left_mode(), LeftMode::Pages);
    }

    #[test]
    fn toggle_search_opens_and_closes() {
        let mut app = App::new();
        app.toggle_search();
        assert!(app.search().is_open());
        assert_eq!(app.search().current_position(), None);
        app.toggle_search();
        assert!(!app.search().is_open());
        assert_eq!(app.search().current_position(), None);
    }

    #[test]
    fn query_populates_results_from_document() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        app.on_query("Provoli fixture");

        assert_eq!(app.search().current_position(), Some((1, 2)));
        assert_eq!(app.search().current_match().expect("a match").page, 0);
        // Both fixture pages match; the highlights are driven off this list.
        assert_eq!(app.search().matches().len(), 2);
        Ok(())
    }

    #[test]
    fn empty_query_holds_no_results() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        app.on_query("Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));
        app.on_query("");

        assert_eq!(app.search().current_position(), None);
        assert!(app.search().current_match().is_none());
        assert!(app.search().matches().is_empty());
        Ok(())
    }

    #[test]
    fn closing_search_holds_no_results() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.toggle_search();
        app.on_query("Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));
        app.toggle_search();

        assert!(!app.search().is_open());
        assert_eq!(app.search().current_position(), None);
        assert!(app.search().query().is_empty());
        // No matches while closed, so no highlights are drawn.
        assert!(app.search().matches().is_empty());
        Ok(())
    }

    #[test]
    fn reopening_search_with_same_query_reruns_search() -> Result<(), crate::core::open::OpenError>
    {
        let mut app = search_app()?;
        app.toggle_search();
        app.on_query("Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));
        app.toggle_search();
        assert!(app.search().matches().is_empty());

        // The field reopens empty; the same query re-runs the search.
        app.toggle_search();
        assert!(app.search().query().is_empty());
        app.on_query("Provoli fixture");

        assert_eq!(app.search().current_position(), Some((1, 2)));
        assert_eq!(app.search().matches().len(), 2);
        Ok(())
    }

    #[test]
    fn set_document_resets_search_state() -> Result<(), crate::core::open::OpenError> {
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/sample.pdf"
        ));
        let mut app = search_app()?;
        app.toggle_search();
        app.on_query("Provoli fixture");
        assert_eq!(app.search().current_position(), Some((1, 2)));

        // A second document instance stands in for a document change.
        app.set_document(Arc::new(crate::core::open::open_document(path)?));

        // No result state survives the document change.
        assert!(!app.search().is_open());
        assert!(app.search().query().is_empty());
        assert!(app.search().matches().is_empty());
        assert_eq!(app.search().current_position(), None);
        Ok(())
    }

    #[test]
    fn query_without_document_holds_no_results() {
        let mut app = App::new();
        app.toggle_search();
        app.on_query("Provoli fixture");

        assert_eq!(app.search().current_position(), None);
        assert!(app.search().current_match().is_none());
    }

    #[test]
    fn search_step_wraps_around_at_both_ends() -> Result<(), crate::core::open::OpenError> {
        let mut state = fixture_search_state("Provoli fixture")?;
        assert_eq!(state.current_position(), Some((1, 2)));

        state.step(true);
        assert_eq!(state.current_position(), Some((2, 2)));
        // Next from the last wraps to the first.
        state.step(true);
        assert_eq!(state.current_position(), Some((1, 2)));
        // Previous from the first wraps to the last.
        state.step(false);
        assert_eq!(state.current_position(), Some((2, 2)));
        Ok(())
    }

    #[test]
    fn search_step_single_result_stays_put() -> Result<(), crate::core::open::OpenError> {
        // "one" matches only the first fixture page.
        let mut state = fixture_search_state("one")?;
        assert_eq!(state.current_position(), Some((1, 1)));

        state.step(true);
        assert_eq!(state.current_position(), Some((1, 1)));
        state.step(false);
        assert_eq!(state.current_position(), Some((1, 1)));
        Ok(())
    }

    #[test]
    fn search_step_without_matches_is_a_noop() -> Result<(), crate::core::open::OpenError> {
        let mut state = fixture_search_state("no such string")?;
        assert_eq!(state.current_position(), None);

        state.step(true);
        state.step(false);
        assert_eq!(state.current_position(), None);
        Ok(())
    }

    #[test]
    fn on_search_step_lands_both_panes_on_the_result_page()
    -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        // Two distinct page heights, so the tops are not equal.
        app.prepare_pages(&[(1224, 1224), (1584, 1584)]);
        app.prepare_thumbnails(&[(306, 396), (306, 396)]);
        app.toggle_search();
        app.on_query("Provoli fixture");

        // Both matches are on distinct pages; step to the second.
        let (main_top, left_top) = app.on_search_step(true).expect("steps to a match");
        assert_eq!(main_top, 1224.0 + PAGE_SPACING as f32);
        assert_eq!(left_top, 396.0 + THUMBNAIL_SPACING as f32);
        // The jump is remembered, so a scroll report naming the same
        // page produces no resync command.
        assert!(app.on_scrolled(Pane::Main, main_top + 5.0).is_none());
        Ok(())
    }

    #[test]
    fn on_search_step_closed_is_a_noop() -> Result<(), crate::core::open::OpenError> {
        let mut app = search_app()?;
        app.prepare_pages(&[(1224, 1584), (1224, 1584)]);
        app.prepare_thumbnails(&[(306, 396), (306, 396)]);

        assert!(app.on_search_step(true).is_none());
        assert!(app.on_search_step(false).is_none());
        Ok(())
    }

    #[test]
    fn has_page_tracks_state() {
        let mut app = App::new();
        assert!(!app.has_page());
        // A pending slot reserves space but is not a shown page.
        app.prepare_pages(&[(2, 2)]);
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
        app.prepare_pages(&[(100, 100), (200, 200)]);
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
    fn on_scrolled_in_bookmark_mode_does_not_sync() {
        let mut app = two_page_app();
        app.toggle_left_mode(); // Pages -> Bookmarks
        // The bookmark list's offset is in bookmark-row units, so a
        // left-pane report must not move the main pane or update the
        // current page.
        assert!(app.on_scrolled(Pane::Left, 50.0).is_none());
        assert_eq!(app.current_page, 0);
        // The main pane still tracks its top page (task 019 recenters the
        // previews on it), without commanding the bookmark list.
        assert!(app.on_scrolled(Pane::Main, 150.0).is_none());
        assert_eq!(app.current_page, 1);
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
