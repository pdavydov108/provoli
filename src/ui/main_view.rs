//! The main pane: the document page area, with yellow highlights on the
//! active search's matches, the search result's counter floating in the
//! top corner while the search is open (task 067), wrapped in the
//! Ctrl+wheel zoom widget (task 059).

use cosmic::Element;
use cosmic::iced::Length;
use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::tree::{self, Tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay};
use cosmic::iced::keyboard;
use cosmic::iced::widget::canvas::{Canvas, Program};
use cosmic::iced::widget::container::Container;
use cosmic::iced::widget::image::Image;
use cosmic::iced::widget::scrollable::{Scrollable, Viewport};
use cosmic::iced::widget::{Column, Stack, canvas, text};
use cosmic::iced::{Alignment, ContentFit, Event, Point, Rectangle, Size, Vector};

use crate::core::search::Match;

use super::{
    PAGE_SPACING, PANE_COLOR, PageState, Pane, SearchState, Zoom, pane_container,
    pane_container_opaque,
};

/// The color of the search result highlights: a translucent yellow, so the
/// matched text stays readable underneath.
const HIGHLIGHT_COLOR: cosmic::iced::Color = cosmic::iced::Color::from_rgba(1.0, 1.0, 0.0, 0.5);

/// The fill of a pending page's loading indicator: slightly lighter than
/// the pane, so the reserved area reads as "working", not empty.
const PENDING_PAGE_COLOR: cosmic::iced::Color = cosmic::iced::Color::from_rgb8(0x2f, 0x2f, 0x2f);
/// The color of the pending page's loading note: a muted gray, subtle
/// against the page fill, but above the WCAG 4.5:1 contrast bar on the
/// `#2f2f2f` fill (task 082) — ≈ 4.1:1 at `#8f8f8f`, ≈ 5.3:1 here.
const PENDING_PAGE_TEXT_COLOR: cosmic::iced::Color =
    cosmic::iced::Color::from_rgb8(0xa3, 0xa3, 0xa3);

/// The main pane: all pages as a continuous scrollable column, or an
/// empty placeholder until a document loads. `on_scroll` reports the
/// user's scroll offset in pixels from the top of the content, and the
/// pane's viewport height. `matches` are the active search's results,
/// highlighted in yellow on their pages, scaled by `zoom` — the pane's
/// render scale (task 059). `on_zoom` reports a zoom change from the
/// Ctrl+wheel wrapper. While `search` is open, its result counter
/// floats in the pane's top corner (task 067). While no document is
/// open (`has_document` is false), a centered muted hint floats over
/// the pane (task 081) — the condition is the App's document state,
/// not the page list: a loading document's pending placeholders are
/// pages, and they carry no hint.
pub fn main_view<'a, M: 'a>(
    pages: &'a [PageState],
    matches: &'a [Match],
    zoom: f32,
    search: &'a SearchState,
    has_document: bool,
    on_scroll: impl Fn(f32, f32) -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
) -> cosmic::Element<'a, M> {
    let pages: Vec<cosmic::Element<'a, M>> = pages
        .iter()
        .enumerate()
        .map(|(index, page)| page_element(page, matches, index, zoom))
        .collect();
    let column = Column::with_children(pages).spacing(PAGE_SPACING);
    let scrollable = Scrollable::new(column)
        .id(Pane::Main.id())
        .on_scroll(move |viewport: Viewport| {
            on_scroll(viewport.absolute_offset().y, viewport.bounds().height)
        })
        .width(Length::Fill)
        .height(Length::Fill);
    // The Ctrl+wheel wrapper (task 059): while Ctrl is held, the wheel
    // over the pane zooms instead of scrolling.
    let pane = Container::new(ZoomWheel::new(scrollable, on_zoom))
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(10)
        .class(pane_container(PANE_COLOR));
    // The pane's passive layers: the empty-state hint while no document
    // is open (task 081) and the search's counter in the top corner
    // while the search is open (task 067). Plain stacks, not iced
    // overlays — the layers capture no events, so the wheel and presses
    // still reach the scrollable below (iced dispatches events to the
    // whole tree; a text captures nothing). The fill layers do the
    // positioning: the vendored iced has no element alignment.
    let hint = (!has_document).then(|| empty_hint().into());
    let counter = search_counter(search).map(|counter| {
        Column::new()
            .push(counter)
            .align_x(Alignment::Start)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    });
    // Always a Stack, even with no layers (task 167): the widget at
    // this level used to switch between the bare pane and a Stack, and
    // iced rebuilds a subtree wholesale when the widget type above a
    // node changes — the scrollable's state, and with it the scroll
    // offset, dies with the old subtree. Keeping the Stack present and
    // the layers optional children holds the pane's subtree shape —
    // and its scroll — stable as the layers come and go.
    let mut layers = vec![pane.into()];
    layers.extend(hint);
    layers.extend(counter);
    Stack::with_children(layers).into()
}

/// The search result's counter, floating in the main pane's top corner
/// while the search is open (task 067): the current result's position
/// and the total, or that there are no results. `None` while the search
/// is closed — nothing is rendered.
fn search_counter<'a, M: 'a>(search: &'a SearchState) -> Option<cosmic::Element<'a, M>> {
    let label = match search.current_position() {
        Some((position, total)) => format!("{position} of {total} results"),
        // No matches while the field is open.
        None if search.is_open() => "no results".to_string(),
        // The counter is only shown while the search is open.
        None => return None,
    };
    Some(
        Container::new(text(label).size(COUNTER_TEXT_SIZE))
            .padding(counter_padding())
            .class(pane_container(COUNTER_COLOR))
            .into(),
    )
}

/// The counter's fill: the pane's neutral chip — `HIGHLIGHT_COLOR`, one
/// step lighter than the pane, so it reads as floating above it (the
/// properties popup's panel, task 066).
const COUNTER_COLOR: cosmic::iced::Color = super::HIGHLIGHT_COLOR;
/// The counter's text size.
const COUNTER_TEXT_SIZE: f32 = 14.0;
/// The counter's padding (task 098): the theme's `space_xxs`.
fn counter_padding() -> f32 {
    cosmic::theme::spacing().space_xxs as f32
}

/// The empty-state hint (task 081): the muted note centered in the main
/// pane while no document is open — it must not read as louder than a
/// loading placeholder. It is a layer over the pane, not scrollable
/// content: a fill height inside the scrollable would not resolve to
/// the viewport, and the hint would sit at the top.
fn empty_hint<'a, M: 'a>() -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    Container::new(
        // The menu's trigger is the "File" label (task 099), in the
        // COSMIC header (task 102) — the ⋮ the hint used to name is
        // gone.
        text("No document open — open a file from the File menu")
            .class(cosmic::theme::Text::Color(PENDING_PAGE_TEXT_COLOR)),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
}

/// One page: its image once rendered (with the search highlights
/// overlaid when the page has matches), or a subtle loading indicator
/// that reserves the page's space while the background render is
/// running. `zoom` is the pane's render scale, which the highlights are
/// scaled by (task 059).
fn page_element<'a, M: 'a>(
    page: &'a PageState,
    matches: &'a [Match],
    index: usize,
    zoom: f32,
) -> cosmic::Element<'a, M> {
    let height = Length::Fixed(page.height as f32);
    let Some(image) = &page.image else {
        return pending_page(height, index + 1).into();
    };
    // Ref-counted clone: cheap, and the widget takes ownership.
    let image: Image = Image::new(image.clone()).width(Length::Fill).height(height);
    // Overlay the highlights only on pages that actually have some; the
    // canvas sits on top of the image at the same size, so it is
    // positioned exactly over the rendered page.
    let highlights = page_highlights(matches, index, page.height, zoom);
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
fn pending_page<'a, M: 'a>(
    height: Length,
    page: usize,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    Container::new(
        text(format!("Page {page} — loading…"))
            .size(16)
            .class(cosmic::theme::Text::Color(PENDING_PAGE_TEXT_COLOR)),
    )
    .width(Length::Fill)
    .height(height)
    .center_x(Length::Fill)
    .center_y(height)
    // Opaque (task 127): the placeholder stands in for the (opaque)
    // page, so it does not frost with the pane around it.
    .class(pane_container_opaque(PENDING_PAGE_COLOR))
}

/// The main pane's Ctrl+wheel zoom wrapper (task 059), around the pane's
/// scrollable.
///
/// While the Ctrl key is held, a wheel over the pane publishes a zoom
/// and consumes the event — the scrollable is never told of it, so the
/// pane does not scroll. Everything else (the plain wheel, a wheel with
/// y = 0, and every other event) passes through to the wrapped
/// scrollable. The wheel's direction follows iced's own image viewer:
/// a positive y delta zooms in, a negative one zooms out.
///
/// The Ctrl state lives in the widget's tree state, refreshed on
/// `ModifiersChanged` and kept by iced across view rebuilds, so no
/// subscription is needed (all widgets receive every event).
struct ZoomWheel<'a, M> {
    /// The wrapped scrollable.
    child: cosmic::Element<'a, M>,
    /// Reports a zoom change: `In` for a positive wheel y, `Out` for a
    /// negative one.
    on_zoom: Box<dyn Fn(Zoom) -> M + 'a>,
}

impl<'a, M> ZoomWheel<'a, M> {
    /// Wraps `child`, reporting a zoom on each Ctrl+wheel tick.
    pub fn new(child: impl Into<cosmic::Element<'a, M>>, on_zoom: impl Fn(Zoom) -> M + 'a) -> Self {
        Self {
            child: child.into(),
            on_zoom: Box::new(on_zoom),
        }
    }
}

impl<'a, M: 'a> From<ZoomWheel<'a, M>> for cosmic::Element<'a, M> {
    fn from(wheel: ZoomWheel<'a, M>) -> Self {
        Element::new(wheel)
    }
}

/// The wrapper's tree state: whether the Ctrl key is held right now.
struct WheelState {
    /// The Ctrl key is held, from the last `ModifiersChanged`.
    ctrl: bool,
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for ZoomWheel<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<WheelState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(WheelState { ctrl: false })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &cosmic::iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<WheelState>();
        match event {
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.ctrl = modifiers.control();
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta })
                if state.ctrl && cursor.position_over(layout.bounds()).is_some() =>
            {
                let y = match *delta {
                    mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
                };
                if y != 0.0 {
                    // The wheel zooms instead of scrolling: publish the
                    // change and consume the event — the scrollable
                    // never sees it.
                    shell.publish((self.on_zoom)(if y > 0.0 { Zoom::In } else { Zoom::Out }));
                    shell.capture_event();
                    return;
                }
            }
            _ => {}
        }
        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &cosmic::iced::Renderer,
    ) -> mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut cosmic::iced::Renderer,
        theme: &cosmic::Theme,
        renderer_style: &cosmic::iced::advanced::renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            renderer_style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &cosmic::iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, cosmic::Theme, cosmic::Renderer>> {
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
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

impl<M> Program<M, cosmic::Theme, cosmic::Renderer> for HighlightProgram {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &cosmic::iced::Renderer,
        _theme: &cosmic::Theme,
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
    use crate::ui::DEFAULT_ZOOM;
    use cosmic::iced::widget::image::Handle;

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
        let search = SearchState::default();
        let _pane = main_view(
            &pages,
            matches,
            DEFAULT_ZOOM,
            &search,
            true,
            |_, _| (),
            |_| (),
        );
    }

    #[test]
    fn main_view_with_pending_page() {
        let pages = [pending(2, 2)];
        let matches: &[Match] = &[];
        let search = SearchState::default();
        let _pane = main_view(
            &pages,
            matches,
            DEFAULT_ZOOM,
            &search,
            true,
            |_, _| (),
            |_| (),
        );
    }

    #[test]
    fn main_view_without_pages() {
        // No document: the pane's content is the empty-state hint.
        let pages: [PageState; 0] = [];
        let matches: &[Match] = &[];
        let search = SearchState::default();
        let _pane = main_view(
            &pages,
            matches,
            DEFAULT_ZOOM,
            &search,
            false,
            |_, _| (),
            |_| (),
        );
    }

    #[test]
    fn main_view_with_rendered_page_and_match() {
        let pages = [rendered(1224, 1584), rendered(1224, 1584)];
        let matches = [match_on(0, 129.4), match_on(1, 128.1)];
        let search = SearchState::default();
        let _pane = main_view(
            &pages,
            &matches,
            DEFAULT_ZOOM,
            &search,
            true,
            |_, _| (),
            |_| (),
        );
    }

    #[test]
    fn zoom_wheel_wraps_a_widget() {
        // The wrapper is a plain widget: it builds around any child, with
        // a zoom callback of the pane's message type.
        let _wheel = ZoomWheel::new(text("a page"), |zoom| zoom);
    }

    #[test]
    fn highlights_flip_and_scale_the_fixture_match() {
        // The fixture page is 792 pt tall; at the render scale that is
        // 1584 px. A match at point (72, 720), 12 pt tall, sits 60 pt
        // (120 px) below the page top and 72 pt (144 px) from the left.
        let matches = [match_on(0, 129.4), match_on(1, 128.1)];

        let highlights = page_highlights(&matches, 0, 1584, DEFAULT_ZOOM);

        assert_eq!(highlights.len(), 1, "only this page's matches");
        assert_eq!(highlights[0].x, 144.0);
        assert_eq!(highlights[0].y, 120.0);
        assert_eq!(highlights[0].width, 258.8);
        assert_eq!(highlights[0].height, 24.0);
    }

    #[test]
    fn highlights_without_matches_are_empty() {
        let matches: [Match; 0] = [];

        assert!(page_highlights(&matches, 0, 1584, DEFAULT_ZOOM).is_empty());
    }

    #[test]
    fn highlights_scale_with_the_zoom() {
        // The same match at a non-default zoom scales with it: half the
        // default's distance from the page top and left.
        let matches = [match_on(0, 129.4)];
        let height_px = (792.0 * 1.0) as u32; // 100%: 792 px

        let highlights = page_highlights(&matches, 0, height_px, 1.0);

        assert_eq!(highlights[0].x, 72.0, "scaled by the zoom");
        assert_eq!(highlights[0].y, 60.0, "scaled by the zoom");
        assert_eq!(highlights[0].width, 129.4);
        assert_eq!(highlights[0].height, 12.0);
    }
}
