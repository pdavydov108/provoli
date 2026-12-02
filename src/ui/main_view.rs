//! The main pane: the document page area, with yellow highlights on the
//! active search's matches.

use iced::Length;
use iced::widget::canvas::{Canvas, Program};
use iced::widget::container::Container;
use iced::widget::image::Image;
use iced::widget::scrollable::{Scrollable, Viewport};
use iced::widget::{Column, Stack, canvas, text};
use iced::{ContentFit, Point, Rectangle, Size, Vector, mouse};

use crate::core::search::Match;

use super::{PAGE_SCALE, PAGE_SPACING, PANE_COLOR, PageState, Pane, pane_style};

/// The color of the search result highlights: a translucent yellow, so the
/// matched text stays readable underneath.
const HIGHLIGHT_COLOR: iced::Color = iced::Color::from_rgba(1.0, 1.0, 0.0, 0.5);

/// The fill of a pending page's loading indicator: slightly lighter than
/// the pane, so the reserved area reads as "working", not empty.
const PENDING_PAGE_COLOR: iced::Color = iced::Color::from_rgb8(0x2f, 0x2f, 0x2f);
/// The color of the pending page's loading note: a muted gray, subtle
/// against the page fill.
const PENDING_PAGE_TEXT_COLOR: iced::Color = iced::Color::from_rgb8(0x8f, 0x8f, 0x8f);

/// The main pane: all pages as a continuous scrollable column, or an
/// empty placeholder until a document loads. `on_scroll` reports the
/// user's scroll offset in pixels from the top of the content, and the
/// pane's viewport height. `matches` are the active search's results,
/// highlighted in yellow on their pages.
pub fn main_view<'a, M: 'a>(
    pages: &'a [PageState],
    matches: &'a [Match],
    on_scroll: impl Fn(f32, f32) -> M + 'a,
) -> Container<'a, M> {
    let pages: Vec<iced::Element<'a, M>> = pages
        .iter()
        .enumerate()
        .map(|(index, page)| page_element(page, matches, index))
        .collect();
    let column = Column::with_children(pages).spacing(PAGE_SPACING);
    let scrollable = Scrollable::new(column)
        .id(Pane::Main.id())
        .on_scroll(move |viewport: Viewport| {
            on_scroll(viewport.absolute_offset().y, viewport.bounds().height)
        })
        .width(Length::Fill)
        .height(Length::Fill);
    Container::new(scrollable)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .style(|_| pane_style(PANE_COLOR))
}

/// One page: its image once rendered (with the search highlights
/// overlaid when the page has matches), or a subtle loading indicator
/// that reserves the page's space while the background render is
/// running.
fn page_element<'a, M: 'a>(
    page: &'a PageState,
    matches: &'a [Match],
    index: usize,
) -> iced::Element<'a, M> {
    let height = Length::Fixed(page.height as f32);
    let Some(image) = &page.image else {
        return pending_page(height, index + 1).into();
    };
    // Ref-counted clone: cheap, and the widget takes ownership.
    let image: Image = Image::new(image.clone()).width(Length::Fill).height(height);
    // Overlay the highlights only on pages that actually have some; the
    // canvas sits on top of the image at the same size, so it is
    // positioned exactly over the rendered page.
    let highlights = page_highlights(matches, index, page.height, PAGE_SCALE);
    if highlights.is_empty() {
        return image.into();
    }
    let canvas = Canvas::new(HighlightProgram {
        highlights,
        size: Size::new(page.width as f32, page.height as f32),
    })
    .width(Length::Fill)
    .height(height);
    Stack::with_children([image.into(), canvas.into()]).into()
}

/// A pending page's loading indicator: a light fill with a centered
/// "Page N — loading…" note (the page's 1-based number, so the user
/// sees *which* page is still loading, task 058), at the reserved pixel
/// size, so a not-yet-rendered page is distinguishable from an empty
/// document.
fn pending_page<'a, M: 'a>(height: Length, page: usize) -> Container<'a, M> {
    Container::new(
        text(format!("Page {page} — loading…"))
            .size(16)
            .color(PENDING_PAGE_TEXT_COLOR),
    )
    .width(Length::Fill)
    .height(height)
    .center_x(Length::Fill)
    .center_y(height)
    .style(|_| pane_style(PENDING_PAGE_COLOR))
}

/// The matches on `page` as highlight rectangles in page pixel space
/// (top-left origin). The core reports PDF coordinates (points, origin
/// bottom-left), so the y is flipped against the page height and
/// everything is scaled by the render scale.
fn page_highlights(
    matches: &[Match],
    page: usize,
    height_px: u32,
    scale: f32,
) -> Vec<Rectangle<f32>> {
    let height_px = height_px as f32;
    matches
        .iter()
        .filter(|match_| match_.page == page)
        .map(|match_| {
            let rect = &match_.rect;
            Rectangle::new(
                Point::new(rect.x * scale, height_px - (rect.y + rect.height) * scale),
                Size::new(rect.width * scale, rect.height * scale),
            )
        })
        .collect()
}

/// A canvas program that fills the page's search highlights in yellow.
struct HighlightProgram {
    /// The highlights in page pixel space (top-left origin).
    highlights: Vec<Rectangle<f32>>,
    /// The page's pixel size at the render scale.
    size: Size,
}

impl<M> Program<M> for HighlightProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &iced::Renderer,
        _theme: &iced::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        // The Image widget draws the page contain-fit and centered; place
        // the highlights the same way. The canvas translates its geometry
        // to its own position, so work in local coordinates (0,0 = the
        // canvas's top-left) against the canvas's size, not its bounds.
        let size = bounds.size();
        let fit = ContentFit::Contain.fit(self.size, size);
        let scale = fit.width / self.size.width;
        let origin = Point::new(
            size.width / 2.0 - fit.width / 2.0,
            size.height / 2.0 - fit.height / 2.0,
        );
        let mut frame = canvas::Frame::new(renderer, size);
        for highlight in &self.highlights {
            frame.fill_rectangle(
                origin + Vector::new(highlight.x * scale, highlight.y * scale),
                Size::new(highlight.width * scale, highlight.height * scale),
                HIGHLIGHT_COLOR,
            );
        }
        vec![frame.into_geometry()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced::widget::image::Handle;

    fn dummy_page() -> Handle {
        Handle::from_rgba(2, 2, vec![255u8; 16])
    }

    fn rendered(width: u32, height: u32) -> PageState {
        PageState {
            width,
            height,
            image: Some(dummy_page()),
        }
    }

    fn pending(width: u32, height: u32) -> PageState {
        PageState {
            width,
            height,
            image: None,
        }
    }

    /// A match on `page` at the fixture's span position: PDF point
    /// (72, 720), 12 pt tall, `width` pt wide.
    fn match_on(page: usize, width: f32) -> Match {
        use pdf_oxide::geometry::Rect;

        Match {
            page,
            rect: Rect::new(72.0, 720.0, width, 12.0),
        }
    }

    #[test]
    fn main_view_with_rendered_page() {
        let pages = [rendered(2, 2)];
        let matches: &[Match] = &[];
        let _pane = main_view(&pages, matches, |_, _| ());
    }

    #[test]
    fn main_view_with_pending_page() {
        let pages = [pending(2, 2)];
        let matches: &[Match] = &[];
        let _pane = main_view(&pages, matches, |_, _| ());
    }

    #[test]
    fn main_view_without_pages() {
        let pages: [PageState; 0] = [];
        let matches: &[Match] = &[];
        let _pane = main_view(&pages, matches, |_, _| ());
    }

    #[test]
    fn main_view_with_rendered_page_and_match() {
        let pages = [rendered(1224, 1584), rendered(1224, 1584)];
        let matches = [match_on(0, 129.4), match_on(1, 128.1)];
        let _pane = main_view(&pages, &matches, |_, _| ());
    }

    #[test]
    fn highlights_flip_and_scale_the_fixture_match() {
        // The fixture page is 792 pt tall; at the render scale that is
        // 1584 px. A match at point (72, 720), 12 pt tall, sits 60 pt
        // (120 px) below the page top and 72 pt (144 px) from the left.
        let matches = [match_on(0, 129.4), match_on(1, 128.1)];

        let highlights = page_highlights(&matches, 0, 1584, PAGE_SCALE);

        assert_eq!(highlights.len(), 1, "only this page's matches");
        assert_eq!(highlights[0].x, 144.0);
        assert_eq!(highlights[0].y, 120.0);
        assert_eq!(highlights[0].width, 258.8);
        assert_eq!(highlights[0].height, 24.0);
    }

    #[test]
    fn highlights_without_matches_are_empty() {
        let matches: [Match; 0] = [];

        assert!(page_highlights(&matches, 0, 1584, PAGE_SCALE).is_empty());
    }
}
