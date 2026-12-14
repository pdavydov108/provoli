//! The main pane: the document page area, with yellow highlights on the
//! active search's matches, the search result's counter floating in the
//! top corner while the search is open (task 067), wrapped in the
//! Ctrl+wheel zoom widget (task 059).

use cosmic::Element;
use cosmic::iced::Length;
use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::tree::{self, Tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, clipboard, layout, mouse, overlay};
use cosmic::iced::keyboard;
use cosmic::iced::widget::canvas::{Canvas, Program};
use cosmic::iced::widget::container::Container;
use cosmic::iced::widget::image::Image;
use cosmic::iced::widget::scrollable::{Scrollable, Viewport};
use cosmic::iced::widget::{Column, MouseArea, Space, Stack, canvas, text};
use cosmic::iced::{Alignment, ContentFit, Event, Point, Rectangle, Size, Vector};

use crate::core::search::Match;
use crate::core::selection::Selection;

use super::properties::{PANEL_COLOR, PanelOverlay};
use super::{
    PAGE_SPACING, PANE_COLOR, PageState, Pane, SearchState, Zoom, pane_container,
    pane_container_opaque,
};

/// The color of the current match's highlight (task 211): a darker,
/// more saturated amber than the yellow, so the match the reader is
/// on reads apart from the rest of the results.
const CURRENT_HIGHLIGHT_COLOR: cosmic::iced::Color =
    cosmic::iced::Color::from_rgba(1.0, 0.72, 0.0, 0.8);

/// The color of the search result highlights: a translucent yellow, so the
/// matched text stays readable underneath.
const HIGHLIGHT_COLOR: cosmic::iced::Color = cosmic::iced::Color::from_rgba(1.0, 1.0, 0.0, 0.5);

/// The color of the selection's highlight (task 169): a translucent
/// blue — the convention for selected text — so the selected glyphs
/// stay readable underneath, like the yellow search highlights.
const SELECTION_COLOR: cosmic::iced::Color = cosmic::iced::Color::from_rgba(0.30, 0.55, 0.95, 0.45);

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
/// render scale (task 059). `selection` is the text selection (task
/// 169), highlighted in the selection color on its page. `on_zoom`
/// reports a zoom change from the Ctrl+wheel wrapper;
/// `on_selection_press`, `on_selection_drag`, and `on_selection_word`
/// report the selection wrapper's press, drag, and double-press over
/// the pages (tasks 169 and 170): the page under the cursor (`None` off
/// every page) and the point in the page's pixel space. `context_menu`
/// is the selection's context menu's open position (task 172), in
/// content space — `None` while the menu is closed — and
/// `on_context_menu` and `on_context_menu_close` report the wrapper's
/// right-press and the menu's close. While `search`
/// is open, its result counter floats in the
/// pane's top corner (task 067). While no document nor book is open
/// (`has_document` and `has_book` both false), a centered muted hint
/// floats over the pane (task 081) — the condition is the App's open
/// state, not the page list: a loading file's pending placeholders are
/// pages, and they carry no hint.
// The pane's view data plus one closure per interactive widget; a
// parameter struct would hide the wiring this function exists to
// show.
#[allow(
    clippy::too_many_arguments,
    reason = "the pane's view data, one closure per interactive widget"
)]
pub fn main_view<'a, M: 'a + Clone>(
    pages: &'a [PageState],
    // The active search's results — a document's or a book's (task
    // 206), mapped onto the pages the overlay draws them on. The
    // lifetime is independent of `'a`: the matches are consumed into
    // the overlays' owned data as the elements are built.
    matches: &[Match],
    // The index of the current match in `matches` (task 211): the one
    // the overlay draws apart in the darker color. `None` with the
    // field closed or no matches.
    current: Option<usize>,
    selection: Option<&'a Selection>,
    zoom: f32,
    search: &'a SearchState,
    has_document: bool,
    has_book: bool,
    context_menu: Option<Point>,
    on_scroll: impl Fn(f32, f32) -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_selection_press: impl Fn(Option<usize>, Point) -> M + 'a,
    on_selection_drag: impl Fn(Option<usize>, Point) -> M + 'a,
    on_selection_word: impl Fn(Option<usize>, Point) -> M + 'a,
    on_context_menu: impl Fn(Option<usize>, Point, Point) -> M + 'a,
    on_context_menu_close: impl Fn() -> M + 'a,
) -> cosmic::Element<'a, M> {
    // The pane's content: the open file's pages — a document's PDF
    // pages or, while a book is open (task 185), its shown chapter's
    // rendered pages: the same slots and machinery either way. The
    // wrappers below keep their shape either way (task 167); over a
    // book's pages the selection and context-menu wrappers find no
    // text to select (a book has no PDF text layer), so they stay
    // inert.
    let elements: Vec<cosmic::Element<'a, M>> = pages
        .iter()
        .enumerate()
        .map(|(index, page)| page_element(page, matches, current, selection, index, zoom))
        .collect();
    let column = Column::with_children(elements).spacing(PAGE_SPACING);
    // The selection wrapper (task 169) sits inside the scrollable,
    // around the column: the scrollable hands its child a cursor
    // already translated into content space, so the wrapper finds the
    // page under the cursor among the column's child layouts — no
    // page-tops math, and the selection is scroll-invariant for free.
    // The context menu wrapper (task 172) sits around the selection
    // wrapper, one layer deeper in the same subtree: the menu's overlay
    // is positioned in the scrollable's overlay frame — the wrapper
    // computes the position per overlay pass, so the menu tracks the
    // scroll — and the scrollable's state above it stays untouched.
    let selection_text = selection.map(|selection| selection.text.as_str());
    let scrollable = Scrollable::new(ContextMenuWrap::new(
        SelectionWrap::new(
            column,
            pages,
            selection_text,
            on_selection_press,
            on_selection_drag,
            on_selection_word,
            on_context_menu,
        ),
        context_menu,
        selection_text,
        on_context_menu_close,
    ))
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
    // The pane's passive layers: the empty-state hint while neither a
    // document nor a book is open (task 081, 179, 185 — a book's
    // rendered pages stand in for the hint, like the document's pages
    // do) and the search's counter in the top corner while the search
    // is open (task 067). Plain stacks, not iced overlays — the layers
    // capture no events, so the wheel and presses still reach the
    // scrollable below (iced dispatches events to the whole tree; a
    // text captures nothing). The fill layers do the positioning: the
    // vendored iced has no element alignment.
    let hint = (!has_document && !has_book).then(|| empty_hint().into());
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

/// One page: its image once rendered (with the search highlights and
/// the selection overlaid when the page carries them), or a subtle
/// loading indicator that reserves the page's space while the
/// background render is running. `zoom` is the pane's render scale,
/// which the overlays are scaled by (task 059). `selection` is the
/// text selection (tasks 169 and 171), highlighted on the page's own
/// slice when the selection reaches it — and only over a rendered
/// page: the overlay layers sit on the page image, and a pending page
/// reserves its space without one.
fn page_element<'a, M: 'a>(
    page: &'a PageState,
    matches: &[Match],
    current: Option<usize>,
    selection: Option<&'a Selection>,
    index: usize,
    zoom: f32,
) -> cosmic::Element<'a, M> {
    let height = Length::Fixed(page.height as f32);
    let Some(image) = &page.image else {
        return pending_page(height, index + 1).into();
    };
    // Ref-counted clone: cheap, and the widget takes ownership.
    let image: Image = Image::new(image.clone()).width(Length::Fill).height(height);
    // Overlay the highlights and the selection only on the layers that
    // carry something; each canvas sits on top of the image at the same
    // size, so it is positioned exactly over the rendered page.
    // The page's highlights with the current match's box apart (task
    // 211): the yellow list never carries what the darker fill draws.
    let (highlights, current_rect) = page_highlights(matches, index, page.height, zoom, current);
    // The selection's slice on this page (task 171): `None` when the
    // selection does not reach it.
    let selected = selection.and_then(|selection| selection.slice(index));
    if highlights.is_empty() && current_rect.is_none() && selected.is_none() {
        return image.into();
    }
    let size = Size::new(page.width as f32, page.height as f32);
    let mut layers = vec![image.into()];
    if !highlights.is_empty() || current_rect.is_some() {
        layers.push(
            Canvas::new(HighlightProgram {
                highlights,
                current: current_rect,
                color: HIGHLIGHT_COLOR,
                size,
            })
            .width(Length::Fill)
            .height(height)
            .into(),
        );
    }
    if let Some(selection) = selected {
        // The selection's rects are PDF points — the frame the core
        // reports in — mapped to the page's pixel space the same way
        // the highlights are, so both overlays draw through the same
        // contain-fit program.
        let rects: Vec<Rectangle<f32>> = selection
            .rects
            .iter()
            .map(|rect| page_rect(rect, page.height, zoom))
            .collect();
        layers.push(
            Canvas::new(HighlightProgram {
                highlights: rects,
                // The selection carries no current match (task 211):
                // every rect is the selection color.
                current: None,
                color: SELECTION_COLOR,
                size,
            })
            .width(Length::Fill)
            .height(height)
            .into(),
        );
    }
    Stack::with_children(layers).into()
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

/// The main pane's selection wrapper (task 169), around the pane's
/// column of pages — inside the scrollable, so the cursor arrives
/// already translated into content space and the page under the cursor
/// is the column's child whose bounds hold it.
///
/// It publishes a press and each drag movement over the pages — the
/// page under the cursor (`None` in the gaps and off the pages) and
/// the point in the page's pixel space — a double-press as the word
/// under the cursor (task 170), a right-press for the selection's
/// context menu (task 172), and copies the selection on Ctrl+C. It
/// captures nothing but that copy: the press, the drag, and the release
/// reach the scrollable untouched, so the wheel-zoom, the scrollbar
/// drag, and the scroll stay as they were. The cursor over the
/// scrollbar band arrives levitating (the scrollable levitates it
/// there), so the wrapper skips it — the band never starts a selection.
struct SelectionWrap<'a, M> {
    /// The wrapped column of pages.
    child: cosmic::Element<'a, M>,
    /// The pages' pixel sizes, for inverting the contain-fit the page
    /// image is drawn with: the element is the pane's width, the image
    /// centered inside it.
    pages: &'a [PageState],
    /// The selected text to copy on Ctrl+C; `None` while nothing is
    /// selected.
    selection_text: Option<&'a str>,
    /// Reports a press over the pages: the page under the cursor
    /// (`None` off every page) and the point in the page's pixel space.
    on_press: Box<dyn Fn(Option<usize>, Point) -> M + 'a>,
    /// Reports a drag movement over the pages, as the press does.
    on_drag: Box<dyn Fn(Option<usize>, Point) -> M + 'a>,
    /// Reports a double-press over the pages (task 170), as the press
    /// does: the app selects the word under the cursor.
    on_word: Box<dyn Fn(Option<usize>, Point) -> M + 'a>,
    /// Reports a right-press over the pages (task 172), with the
    /// cursor's content-space position — the position the selection's
    /// context menu opens at: the page under the cursor (`None` off
    /// every page), the point in the page's pixel space, and the
    /// position. The state decides whether the press is over the
    /// selection's rects — the wrapper reports the raw hit, as always.
    on_context_menu: Box<dyn Fn(Option<usize>, Point, Point) -> M + 'a>,
}

impl<'a, M> SelectionWrap<'a, M> {
    /// Wraps `child` (the pane's column of pages), publishing the press
    /// and the drag movements over the pages, the double-press as the
    /// word under it, the right-press for the context menu, and copying
    /// the selection on Ctrl+C.
    pub fn new(
        child: impl Into<cosmic::Element<'a, M>>,
        pages: &'a [PageState],
        selection_text: Option<&'a str>,
        on_press: impl Fn(Option<usize>, Point) -> M + 'a,
        on_drag: impl Fn(Option<usize>, Point) -> M + 'a,
        on_word: impl Fn(Option<usize>, Point) -> M + 'a,
        on_context_menu: impl Fn(Option<usize>, Point, Point) -> M + 'a,
    ) -> Self {
        Self {
            child: child.into(),
            pages,
            selection_text,
            on_press: Box::new(on_press),
            on_drag: Box::new(on_drag),
            on_word: Box::new(on_word),
            on_context_menu: Box::new(on_context_menu),
        }
    }
}

impl<'a, M: 'a> From<SelectionWrap<'a, M>> for cosmic::Element<'a, M> {
    fn from(wrap: SelectionWrap<'a, M>) -> Self {
        Element::new(wrap)
    }
}

/// The wrapper's tree state: whether the left button is held over the
/// pages right now — the drag in progress — and the last press's click
/// (task 170), the fork's native double-press tracker's own input. iced
/// keeps both across view rebuilds; the release and the cursor's leaving
/// the window end the drag, and the click window (300 ms, 6 px) ends the
/// double-press window on its own.
struct SelectionState {
    /// The left button is held (a drag is in progress).
    pressed: bool,
    /// The last left press, for the fork's double-press window (task
    /// 170): `mouse::Click` classifies each press against it.
    last_press: Option<mouse::Click>,
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for SelectionWrap<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SelectionState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SelectionState {
            pressed: false,
            last_press: None,
        })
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
        let state = tree.state.downcast_mut::<SelectionState>();
        // The cursor's position, in content space (the scrollable
        // translated it): `None` when it levitates — over the
        // scrollbar band or off the scrollable.
        let position = cursor.position();
        match event {
            // The copy (task 169): Ctrl+C with the control modifier
            // held copies the selection — see `copy_selection`.
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. })
                if !shell.is_event_captured()
                    && modifiers.control()
                    && matches!(key.as_ref(), keyboard::Key::Character("c")) =>
            {
                self.copy_selection(clipboard, shell);
            }
            // The press anchors a selection drag (task 169); a second
            // press within the fork's double-press window selects the
            // word under the cursor instead (task 170) — the native
            // `mouse::Click` classification, the one the bookmark rows
            // rename through. Published, never captured — the
            // scrollable below sees them as before.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if !shell.is_event_captured() =>
            {
                if let Some(position) = position {
                    let click = mouse::Click::new(position, mouse::Button::Left, state.last_press);
                    state.last_press = Some(click);
                    let (page, point) = self.hit_test(layout, Some(position));
                    if click.kind() == mouse::click::Kind::Double {
                        // The word selects; no drag runs from it.
                        state.pressed = false;
                        shell.publish((self.on_word)(page, point));
                    } else {
                        state.pressed = true;
                        shell.publish((self.on_press)(page, point));
                    }
                }
            }
            // The drag moves the focus (task 169), only while the
            // button is held and the cursor is over the pages.
            Event::Mouse(mouse::Event::CursorMoved { .. })
                if state.pressed && position.is_some() =>
            {
                let (page, point) = self.hit_test(layout, position);
                shell.publish((self.on_drag)(page, point));
            }
            // The right-press (task 172): the selection's context menu
            // — the state opens it over the selection's rects and
            // closes it anywhere else, at the cursor's content-space
            // position. Published, never captured: the scrollable
            // ignores right-presses, and while the menu is open its
            // right-press falls through the close area (which captures
            // left presses only) to here — the menu moves or closes.
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
                if !shell.is_event_captured() =>
            {
                if let Some(position) = position {
                    let (page, point) = self.hit_test(layout, Some(position));
                    shell.publish((self.on_context_menu)(page, point, position));
                }
            }
            // The drag ends here — the selection stays, finalized at
            // the last drag (the app overwrites the anchor at the next
            // press). The release and the cursor's leaving the window
            // both end the wrapper's drag.
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Mouse(mouse::Event::CursorLeft) => {
                state.pressed = false;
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

impl<'a, M> SelectionWrap<'a, M> {
    /// The copy (task 169): the selected text goes to the clipboard
    /// here — the widget layer is where iced hands the clipboard out
    /// (the app level has no handle). A focused text field's own copy
    /// wins: the field captures the press before the pane's subtree is
    /// dispatched (the Stack sends the topmost layer first and stops at
    /// a capture), and the app's key subscription never reports a
    /// captured press. Without a selection, nothing is written and the
    /// press stays unconsumed.
    fn copy_selection(&self, clipboard: &mut dyn Clipboard, shell: &mut Shell<'_, M>) {
        if let Some(text) = self.selection_text {
            copy_to_clipboard(clipboard, text);
            shell.capture_event();
        }
    }

    /// The `(page, point)` under the cursor (task 169): the page is the
    /// column's child whose bounds hold the position — `None` in the
    /// gaps between the pages — and the point is the position mapped
    /// into that page's pixel space: the page element draws the page
    /// image contain-fit and centered (the Image widget's convention,
    /// the one the highlight canvas copies), so the position is
    /// un-letterboxed, un-centered, and unscaled by the same fit,
    /// inverted.
    fn hit_test(&self, layout: Layout<'_>, position: Option<Point>) -> (Option<usize>, Point) {
        let Some(position) = position else {
            return (None, Point::ORIGIN);
        };
        let Some((index, bounds)) = layout.children().enumerate().find_map(|(index, child)| {
            let bounds = child.bounds();
            bounds.contains(position).then_some((index, bounds))
        }) else {
            return (None, position);
        };
        let Some(page) = self.pages.get(index) else {
            return (None, position);
        };
        let element = bounds.size();
        let size = Size::new(page.width as f32, page.height as f32);
        let fit = ContentFit::Contain.fit(size, element);
        let scale = fit.width / size.width;
        let origin = Point::new(
            (element.width - fit.width) / 2.0,
            (element.height - fit.height) / 2.0,
        );
        let point = Point::new(
            (position.x - bounds.x - origin.x) / scale,
            (position.y - bounds.y - origin.y) / scale,
        );
        (Some(index), point)
    }
}

/// The copy seam (task 169), shared with the context menu's Copy item
/// (task 172): the text goes to the clipboard here — the widget layer
/// is where iced hands the clipboard out (the app level has no handle,
/// task 169's finding). Both copy paths — the Ctrl+C press and the
/// menu's pick — write through it, so the two read alike.
fn copy_to_clipboard(clipboard: &mut dyn Clipboard, text: &str) {
    clipboard.write(clipboard::Kind::Standard, text.to_owned());
}

/// The [`Id`](cosmic::iced::widget::Id) of the context menu's Copy
/// item (task 172), used to find it in the tests: the item's container
/// carries this id, the way the menu bar's fields do.
pub fn context_menu_copy_id() -> cosmic::iced::widget::Id {
    cosmic::iced::widget::Id::new("context-menu-copy")
}

/// The context menu's Copy item (task 172): the label in the menu's
/// panel styling, and the pick handler. A widget, not a button: the
/// button's `on_press` message reaches the app, and the app has no
/// clipboard handle (task 169's finding) — the pick writes at the
/// widget layer, through the copy seam, and reports the close,
/// capturing so the close area behind does not report a second one.
struct CopyItem<'a, M> {
    /// The labelled container: the panel's fill and padding, carrying
    /// [`context_menu_copy_id`]'s id.
    child: cosmic::Element<'a, M>,
    /// The selected text the pick writes — task 169's seam.
    selection: &'a str,
    /// The close message the pick reports, built at view time (the
    /// `M: Clone` the stored messages of the vendored widgets carry).
    pick: M,
}

impl<'a, M> CopyItem<'a, M> {
    /// The item around `child` (the labelled container), writing
    /// `selection` and reporting `pick` on the press.
    fn new(child: impl Into<cosmic::Element<'a, M>>, selection: &'a str, pick: M) -> Self {
        Self {
            child: child.into(),
            selection,
            pick,
        }
    }
}

impl<'a, M: 'a + Clone> From<CopyItem<'a, M>> for cosmic::Element<'a, M> {
    fn from(item: CopyItem<'a, M>) -> Self {
        Element::new(item)
    }
}

impl<M: Clone> Widget<M, cosmic::Theme, cosmic::Renderer> for CopyItem<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<()>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(())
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
        // The pick: a left press over the item writes the selection and
        // reports the close. The container behind captures nothing, so
        // the check is the overlay's own — an event another overlay
        // captured is not this item's.
        if shell.is_event_captured() {
            return;
        }
        if let Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event
            && cursor.is_over(layout.bounds())
        {
            copy_to_clipboard(clipboard, self.selection);
            shell.publish(self.pick.clone());
            shell.capture_event();
        }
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
}

/// The selection's context menu wrapper (task 172), around the
/// selection wrapper inside the scrollable: while the menu is open, it
/// renders the menu — the Copy item at the right-press's position over
/// the full-viewport close area — as an overlay, the
/// [`properties::popup`](super::properties::popup) shape one layer
/// deeper: the children are the view first, the menu's pieces after it
/// while open.
///
/// The open decision is the app state's — the wrapper reports the raw
/// right-press, the state decides over the selection's rects (tasks
/// 169 and 171's architecture) — so this wrapper only renders what the
/// state says is open, where it says. The menu's position is computed
/// per overlay pass, in the scrollable's overlay frame: the
/// right-press's content-space point plus the scroll correction the
/// pass hands down, so the menu tracks the scroll.
struct ContextMenuWrap<'a, M> {
    /// The children, in tree order: the selection wrapper first, the
    /// menu's pieces (the Copy item, the close area) after it while the
    /// menu is open.
    children: Vec<cosmic::Element<'a, M>>,
    /// The menu's open position (task 172), in content space — the
    /// right-press's cursor position; `None` while closed.
    context_menu: Option<Point>,
}

impl<'a, M: 'a> ContextMenuWrap<'a, M> {
    /// Wraps `child` (the selection wrapper), rendering the menu's
    /// pieces while `context_menu` is open: the Copy item — writing
    /// `selection_text` — and the full-viewport close area. `on_close`
    /// builds the close message, one per piece, as the properties
    /// popup's does.
    pub fn new(
        child: impl Into<cosmic::Element<'a, M>>,
        context_menu: Option<Point>,
        selection_text: Option<&'a str>,
        on_close: impl Fn() -> M + 'a,
    ) -> Self
    where
        M: Clone,
    {
        let mut children = vec![child.into()];
        if let (Some(_), Some(selected)) = (context_menu, selection_text) {
            children.push(
                CopyItem::new(
                    Container::new(text(COPY_LABEL).size(COPY_TEXT_SIZE))
                        .id(context_menu_copy_id())
                        .padding(menu_padding())
                        .class(pane_container(PANEL_COLOR)),
                    selected,
                    on_close(),
                )
                .into(),
            );
            children.push(close_area(on_close()));
        }
        Self {
            children,
            context_menu,
        }
    }
}

impl<'a, M: 'a> From<ContextMenuWrap<'a, M>> for cosmic::Element<'a, M> {
    fn from(wrap: ContextMenuWrap<'a, M>) -> Self {
        Element::new(wrap)
    }
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for ContextMenuWrap<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<()>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(())
    }

    fn children(&self) -> Vec<Tree> {
        self.children
            .iter()
            .map(|child| Tree::new(child.as_widget()))
            .collect()
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(&mut self.children);
    }

    fn size(&self) -> Size<Length> {
        self.children[0].as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &cosmic::iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.children[0]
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
        self.children[0].as_widget_mut().operate(
            &mut tree.children[0],
            layout,
            renderer,
            operation,
        );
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
        self.children[0].as_widget_mut().update(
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
        self.children[0].as_widget().mouse_interaction(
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
        self.children[0].as_widget().draw(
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
        let mut trees = tree.children.iter_mut();
        // The view behind the menu carries its own overlays (the
        // selection wrapper's — none today); the menu's pieces join
        // them in the group, and stand aside while closed. The children
        // invariant — the view first, the pieces only while open — holds
        // by `children()` and `diff()`, so a missing tree is a logic
        // error: report no overlay rather than panic.
        let content_tree = trees.next()?;
        // One iterator over the children, so the view and the pieces
        // are disjoint borrows (all must outlive the group that
        // combines their overlays).
        let (content_el, panel_el, close_el) = {
            let mut widgets = self.children.iter_mut();
            let content = widgets.next()?;
            (content, widgets.next(), widgets.next())
        };
        let content = content_el.as_widget_mut().overlay(
            content_tree,
            layout,
            renderer,
            viewport,
            translation,
        );
        let Some(at) = self.context_menu else {
            return content;
        };
        let (Some(panel_el), Some(panel_tree)) = (panel_el, trees.next()) else {
            return content;
        };
        let (Some(close_el), Some(close_tree)) = (close_el, trees.next()) else {
            return content;
        };
        // The menu's position, in the overlay's viewport frame: the
        // right-press's content-space point, less the scroll — the
        // correction the scrollable's overlay pass hands down (the
        // tooltip's own formula). The panel joins the group before the
        // close area, so a press over the panel is the item's — it
        // captures, and the close area behind skips a captured event,
        // as every mouse area does. The ordering is not a vendored
        // contract: `Group::with_children` sorts by `index()`, and
        // every overlay defaults to the same index, so the insertion
        // order holds only through the sort's equal-key behaviour on a
        // two-child group. The pick test pins it — a backdrop-first
        // dispatch would swallow the pick and fail the clipboard
        // assertion.
        Some(
            overlay::Group::with_children(
                content
                    .into_iter()
                    .chain(std::iter::once(overlay::Element::new(Box::new(
                        PanelOverlay {
                            content: panel_el,
                            tree: panel_tree,
                            position: at + translation,
                        },
                    ))))
                    .chain(std::iter::once(overlay::Element::new(Box::new(
                        PanelOverlay {
                            content: close_el,
                            tree: close_tree,
                            position: Point::ORIGIN,
                        },
                    ))))
                    .collect(),
            )
            .overlay(),
        )
    }
}

/// The menu's close area (task 172): the full-viewport mouse area
/// behind the panel — any left press reports the close, as the
/// properties popup's backdrop does. The right press is not captured
/// here: it falls through to the wrapper below, which re-runs the
/// state's open decision — the menu moves or closes.
fn close_area<'a, M: 'a + Clone>(close: M) -> cosmic::Element<'a, M> {
    MouseArea::new(Space::new().width(Length::Fill).height(Length::Fill))
        .on_press(close)
        .into()
}

/// The Copy item's label.
const COPY_LABEL: &str = "Copy";
/// The Copy item's text size.
const COPY_TEXT_SIZE: f32 = 14.0;
/// The Copy item's padding (task 098's convention): the theme's
/// `space_xs`.
fn menu_padding() -> f32 {
    cosmic::theme::spacing().space_xs as f32
}

/// The page's highlights with the current match apart (task 211): the
/// page's other matches as highlight rectangles in page pixel space
/// (top-left origin), and the current match's box on its own — `None`
/// when the current match sits on another page or there is no current
/// one, so the yellow list never carries what the darker fill draws.
fn page_highlights(
    matches: &[Match],
    page: usize,
    height_px: u32,
    scale: f32,
    current: Option<usize>,
) -> (Vec<Rectangle<f32>>, Option<Rectangle<f32>>) {
    let mut others = Vec::new();
    let mut current_rect = None;
    for (index, match_) in matches.iter().enumerate() {
        if match_.page != page {
            continue;
        }
        let rect = page_rect(&match_.rect, height_px, scale);
        if current == Some(index) {
            current_rect = Some(rect);
        } else {
            others.push(rect);
        }
    }
    (others, current_rect)
}

/// A PDF-point rect mapped to the page's pixel space (top-left origin,
/// scaled by the render scale): the y flipped against the page height —
/// the frame the highlight canvas draws in (task 059). The selection's
/// rects share the mapping (task 169), so both overlays draw through
/// the same contain-fit program.
fn page_rect(rect: &pdf_oxide::geometry::Rect, height_px: u32, scale: f32) -> Rectangle<f32> {
    let height_px = height_px as f32;
    Rectangle::new(
        Point::new(rect.x * scale, height_px - (rect.y + rect.height) * scale),
        Size::new(rect.width * scale, rect.height * scale),
    )
}

/// A canvas program that fills rectangles in one color: the search
/// highlights in yellow (task 067) and the selection's rects in the
/// selection color (task 169) — and the search's current match's box
/// apart in the darker amber (task 211), filled after the rest.
struct HighlightProgram {
    /// The highlights in page pixel space (top-left origin).
    highlights: Vec<Rectangle<f32>>,
    /// The current match's highlight, drawn in `CURRENT_HIGHLIGHT_COLOR`
    /// after the rest; `None` when there is no current match (the
    /// selection's layer carries none).
    current: Option<Rectangle<f32>>,
    /// The fill color.
    color: cosmic::iced::Color,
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
                self.color,
            );
        }
        // The current match's box last, in the darker color (task
        // 211): the match the reader is on reads apart from the rest.
        if let Some(current) = &self.current {
            frame.fill_rectangle(
                origin + Vector::new(current.x * scale, current.y * scale),
                Size::new(current.width * scale, current.height * scale),
                CURRENT_HIGHLIGHT_COLOR,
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
            None,
            None,
            DEFAULT_ZOOM,
            &search,
            true,
            false,
            None,
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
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
            None,
            None,
            DEFAULT_ZOOM,
            &search,
            true,
            false,
            None,
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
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
            None,
            None,
            DEFAULT_ZOOM,
            &search,
            false,
            false,
            None,
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
        );
    }

    #[test]
    fn main_view_with_a_book_builds_its_pages() {
        // A book's rendered pages (task 185): the pane's content is
        // the pages — the same column a document's takes — with the
        // empty-state hint away: a book is open, even with no
        // document.
        let pages = [pending(2, 2)];
        let matches: &[Match] = &[];
        let search = SearchState::default();
        let _pane = main_view(
            &pages,
            matches,
            None,
            None,
            DEFAULT_ZOOM,
            &search,
            false,
            true,
            None,
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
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
            None,
            None,
            DEFAULT_ZOOM,
            &search,
            true,
            false,
            None,
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
        );
    }

    #[test]
    fn main_view_with_a_selection() {
        // The selection over the pages (tasks 169 and 171): the pane
        // builds with the selection's joined text and each page's own
        // slice's rects — the overlay layers' inputs — without the view
        // knowing the geometry.
        let pages = [rendered(1224, 1584), rendered(1224, 1584)];
        let matches: &[Match] = &[];
        let search = SearchState::default();
        let selection = crate::core::selection::Selection {
            pages: vec![
                crate::core::selection::PageSelection {
                    page: 0,
                    range: 0..7,
                    rects: vec![pdf_oxide::geometry::Rect::new(72.0, 720.0, 5.2, 12.0); 7],
                },
                crate::core::selection::PageSelection {
                    page: 1,
                    range: 0..2,
                    rects: vec![pdf_oxide::geometry::Rect::new(72.0, 720.0, 5.2, 12.0); 2],
                },
            ],
            text: "Provoli\nPr".to_string(),
        };
        let _pane = main_view(
            &pages,
            matches,
            None,
            Some(&selection),
            DEFAULT_ZOOM,
            &search,
            true,
            false,
            None,
            |_, _| (),
            |_| (),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
            || (),
        );
    }

    #[test]
    fn zoom_wheel_wraps_a_widget() {
        // The wrapper is a plain widget: it builds around any child, with
        // a zoom callback of the pane's message type.
        let _wheel = ZoomWheel::new(text("a page"), |zoom| zoom);
    }

    #[test]
    fn selection_wrap_wraps_a_column() {
        // The selection wrapper is a plain widget too (task 169): it
        // builds around the pane's column, with the pages' sizes, the
        // selected text, and the press, drag, word, and context-menu
        // callbacks.
        let pages = [rendered(1224, 1584)];
        let _wrap = SelectionWrap::new(
            text("a page"),
            &pages,
            Some("sel"),
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
        );
    }

    #[test]
    fn selection_rects_map_like_the_highlights() {
        // The selection's rects share the highlights' mapping (task
        // 169): the fixture's glyph at PDF point (72, 720), 12 pt tall,
        // lands at the same pixel the highlight of a match there does —
        // 120 px below the page top at the default zoom, 72 px from the
        // left.
        let rect = pdf_oxide::geometry::Rect::new(72.0, 720.0, 5.2, 12.0);
        let mapped = page_rect(&rect, 1584, DEFAULT_ZOOM);
        assert_eq!(mapped.x, 144.0);
        assert_eq!(mapped.y, 120.0);
        assert_eq!(mapped.width, 10.4);
        assert_eq!(mapped.height, 24.0);
    }

    /// The wrapper's hit test against a laid-out column: the children
    /// at the positions the scrollable's child layouts carry, in a
    /// 700-px-wide pane.
    fn column_layout(children: Vec<layout::Node>, height: f32) -> layout::Node {
        layout::Node::with_children(Size::new(700.0, height), children)
    }

    #[test]
    fn selection_wrap_hit_test_inverts_the_contain_fit() {
        // The fixture page at the default zoom (1224x1584 px) in a
        // 700-px-wide pane element: the page image is contain-fit and
        // centered inside the element (scale 700/1224, the origin
        // (0, 339.1)), and the wrapper inverts exactly that (task 169).
        let pages = [rendered(1224, 1584)];
        let wrap = SelectionWrap::new(
            text("a page"),
            &pages,
            None,
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
        );
        let column = column_layout(vec![layout::Node::new(Size::new(700.0, 1584.0))], 1584.0);
        let layout = layout::Layout::new(&column);

        // The element's center maps to the page's center ...
        let (index, point) = wrap.hit_test(layout, Some(Point::new(350.0, 792.0)));
        assert_eq!(index, Some(0));
        assert!((point.x - 612.0).abs() < 0.1, "the x unscales: {point:?}");
        assert!((point.y - 792.0).abs() < 0.1, "the y unorigin: {point:?}");

        // ... and the letterbox's top-left corner maps to the page's
        // top-left corner.
        let (index, point) = wrap.hit_test(layout, Some(Point::new(0.0, 339.1)));
        assert_eq!(index, Some(0));
        assert!(point.x.abs() < 0.1, "the corner's x: {point:?}");
        assert!(point.y.abs() < 0.1, "the corner's y: {point:?}");

        // A point below the page element — the column's space under it —
        // holds no page.
        let (index, _) = wrap.hit_test(layout, Some(Point::new(350.0, 1600.0)));
        assert_eq!(index, None);
    }

    #[test]
    fn selection_wrap_hit_test_finds_the_page_under_the_cursor() {
        // Two stacked pages with the pane's spacing: the hit test finds
        // the page whose element bounds hold the cursor, and maps the
        // point into that page's own pixel space (task 169). The second
        // page is narrower than the element, so it letterboxes on the
        // sides instead.
        let pages = [rendered(1224, 1584), rendered(612, 792)];
        let wrap = SelectionWrap::new(
            text("a page"),
            &pages,
            None,
            |_, _| (),
            |_, _| (),
            |_, _| (),
            |_, _, _| (),
        );
        let second = layout::Node::new(Size::new(700.0, 792.0)).move_to(Point::new(0.0, 1594.0));
        let column = column_layout(
            vec![layout::Node::new(Size::new(700.0, 1584.0)), second],
            2386.0,
        );
        let layout = layout::Layout::new(&column);

        // The second page's center: page two, its own middle — the
        // letterbox's side margin (44 px) unscaled out.
        let (index, point) = wrap.hit_test(layout, Some(Point::new(350.0, 1594.0 + 396.0)));
        assert_eq!(index, Some(1));
        assert!((point.x - 306.0).abs() < 0.1, "the x unscales: {point:?}");
        assert!((point.y - 396.0).abs() < 0.1, "the y unorigin: {point:?}");

        // The gap between the pages holds no page.
        let (index, _) = wrap.hit_test(layout, Some(Point::new(350.0, 1589.0)));
        assert_eq!(index, None);
    }

    #[test]
    fn highlights_flip_and_scale_the_fixture_match() {
        // The fixture page is 792 pt tall; at the render scale that is
        // 1584 px. A match at point (72, 720), 12 pt tall, sits 60 pt
        // (120 px) below the page top and 72 pt (144 px) from the left.
        let matches = [match_on(0, 129.4), match_on(1, 128.1)];

        let (highlights, current) = page_highlights(&matches, 0, 1584, DEFAULT_ZOOM, None);

        assert_eq!(highlights.len(), 1, "only this page's matches");
        assert_eq!(current, None, "no current match to draw apart");
        assert_eq!(highlights[0].x, 144.0);
        assert_eq!(highlights[0].y, 120.0);
        assert_eq!(highlights[0].width, 258.8);
        assert_eq!(highlights[0].height, 24.0);
    }

    /// Task 211: the current match's box leaves the yellow list and
    /// comes back on its own — on its page only. A current match on
    /// another page leaves this page's list whole and the current box
    /// `None`.
    #[test]
    fn the_current_match_highlight_is_drawn_apart() {
        let matches = [match_on(0, 129.4), match_on(1, 128.1)];

        // The current match sits on the page asked about: it leaves
        // the page's list and rides on its own.
        let (highlights, current) = page_highlights(&matches, 0, 1584, DEFAULT_ZOOM, Some(0));
        assert!(highlights.is_empty(), "the current match leaves the list");
        let current = current.expect("the current match's box");
        assert_eq!(current.x, 144.0);
        assert_eq!(current.y, 120.0);

        // The other page keeps its own match whole; the current one
        // sits there, not here.
        let (highlights, current) = page_highlights(&matches, 0, 1584, DEFAULT_ZOOM, Some(1));
        assert_eq!(highlights.len(), 1, "the page's match stays");
        assert_eq!(current, None, "the current match is on the other page");
    }

    #[test]
    fn highlights_without_matches_are_empty() {
        let matches: [Match; 0] = [];

        let (highlights, current) = page_highlights(&matches, 0, 1584, DEFAULT_ZOOM, None);
        assert!(highlights.is_empty());
        assert_eq!(current, None);
    }

    #[test]
    fn highlights_scale_with_the_zoom() {
        // The same match at a non-default zoom scales with it: half the
        // default's distance from the page top and left.
        let matches = [match_on(0, 129.4)];
        let height_px = (792.0 * 1.0) as u32; // 100%: 792 px

        let (highlights, _) = page_highlights(&matches, 0, height_px, 1.0, None);

        assert_eq!(highlights[0].x, 72.0, "scaled by the zoom");
        assert_eq!(highlights[0].y, 60.0, "scaled by the zoom");
        assert_eq!(highlights[0].width, 129.4);
        assert_eq!(highlights[0].height, 12.0);
    }
}
