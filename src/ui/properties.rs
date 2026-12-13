//! The document-properties popup (task 066): a read-only panel listing
//! the open document's /Info fields and basic facts, anchored at the
//! content's top, directly under the COSMIC header (task 102).
//!
//! The panel is an iced overlay (the `Tooltip` pattern): while it is
//! open, the wrapper returns an overlay element, and iced gives it every
//! event before the base widgets. The overlay is a full-viewport
//! backdrop, so any press — outside the panel, on the panel itself, or a
//! re-press on the menu item — reports the close, and the base widgets
//! receive no press at all.
//!
//! The panel's header carries a `Document properties` title and an `×`
//! close button (task 082); both report the same close message — a
//! button press captures its event in iced, so the backdrop does not
//! report it a second time.
//!
//! The overlay wrapper ([`Popup`]), the backdrop ([`popup_backdrop`]),
//! the panel chrome ([`panel_chrome`], [`panel_chrome_body`]), the
//! panel's overlay ([`PanelOverlay`]), and the panel fill
//! ([`PANEL_COLOR`]) are `pub(super)`: the About panel (task 153,
//! `super::about`), the chat settings dialog (task 158,
//! `super::chat_settings`), and the selection's context menu (task
//! 172, `super::main_view`) build through the same pieces, so the
//! popups share the close paths and read alike.

use cosmic::Element;
use cosmic::iced::advanced::widget::Operation;
use cosmic::iced::advanced::widget::tree::{self, Tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, layout, mouse, overlay};
use cosmic::iced::widget::tooltip::Position;
use cosmic::iced::widget::{Column, Container, MouseArea, Row, Space, button, text};
use cosmic::iced::{Alignment, Color, Event, Length, Point, Rectangle, Size, Vector};
// The cosmic helper, not iced's bare constructor: it attaches the
// theme's `Container::Tooltip` class — the dark box behind the label
// (task 190).
use cosmic::widget::tooltip;

use super::pane_container;
use crate::core::properties::Properties;

/// The document-properties popup: `content` wrapped so that, while
/// `properties` is `Some`, the read-only panel is shown above it.
/// `on_close` is reported by every press while the panel is open; the
/// message is pre-built at view time, as the vendored iced's `on_press`
/// takes it.
pub fn popup<'a, M: 'a + Clone>(
    content: cosmic::Element<'a, M>,
    properties: Option<&'a Properties>,
    on_close: impl Fn() -> M + 'a,
) -> cosmic::Element<'a, M> {
    let panel = properties.map(|properties| {
        // One close message for both close paths: the backdrop's press
        // and the panel's `×` button (task 082). `on_close` builds a
        // fresh message per call, so each gets its own.
        popup_backdrop(panel(properties, on_close()), on_close)
    });
    let children = match panel {
        Some(panel) => vec![content, panel],
        None => vec![content],
    };
    Element::new(Popup::new(children))
}

/// The popup's backdrop, shared (task 153): the panel anchored at the
/// content's top — directly under the COSMIC header, which carries the
/// top row (task 102) — over a full-viewport mouse area, so any press
/// reports the close. `on_close` builds the backdrop's own copy of the
/// message; the panel's `×` reports its own (task 082's two-close-path
/// pattern). The About panel builds through it too, so both popups
/// share the anchoring and the close paths.
pub(super) fn popup_backdrop<'a, M: 'a + Clone>(
    panel: Container<'a, M, cosmic::Theme, cosmic::Renderer>,
    on_close: impl Fn() -> M + 'a,
) -> cosmic::Element<'a, M> {
    MouseArea::new(
        Column::new()
            .push(panel.align_x(Alignment::Start))
            .push(Space::new().height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(on_close())
    .into()
}

/// The wrapper, shared (task 153): the view behind the panel, plus the
/// panel's backdrop while the popup is open. The children are held as
/// owned elements, in tree order (the view first, the backdrop second
/// while the popup is open), the way the iced fork's containers hold
/// theirs — its `diff_children` takes them by mutable reference.
pub(super) struct Popup<'a, M> {
    children: Vec<cosmic::Element<'a, M>>,
}

impl<'a, M> Popup<'a, M> {
    /// The wrapper's children, in tree order: the view first, the
    /// backdrop second while the popup is open (the callers' invariant,
    /// [`popup`] and [`super::about::popup`]).
    pub(super) fn new(children: Vec<cosmic::Element<'a, M>>) -> Self {
        Self { children }
    }
}

impl<M> Widget<M, cosmic::Theme, cosmic::Renderer> for Popup<'_, M> {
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
        let mut children = tree.children.iter_mut();
        // The view behind the panel can carry its own overlays (the file
        // menu's dropdown); the panel joins them in the group, and
        // stands alone while closed. The children invariant — content
        // first, the panel's tree only while open — holds by
        // `children()` and `diff()`, so a missing tree is a logic
        // error: report no overlay rather than panic.
        let content_tree = children.next()?;
        // One iterator over the children, so the content and the
        // backdrop are disjoint borrows (both must outlive the group
        // that combines their overlays).
        let (content_el, panel_el) = {
            let mut widgets = self.children.iter_mut();
            let content = widgets.next()?;
            let panel = widgets.next();
            (content, panel)
        };
        let content = content_el.as_widget_mut().overlay(
            content_tree,
            layout,
            renderer,
            viewport,
            translation,
        );
        let Some(panel) = panel_el else {
            return content;
        };
        let panel_tree = children.next()?;
        Some(
            overlay::Group::with_children(
                content
                    .into_iter()
                    .chain(std::iter::once(overlay::Element::new(Box::new(
                        PanelOverlay {
                            content: panel,
                            tree: panel_tree,
                            position: Point::ORIGIN,
                        },
                    ))))
                    .collect(),
            )
            .overlay(),
        )
    }
}

/// The panel's overlay, shared (task 172): forwards the overlay
/// machinery to a popup piece, laid out against the viewport at
/// `position` — the properties popup's backdrop at the viewport's
/// origin, the context menu's (task 172) panel at the right-press's
/// position and its backdrop at the origin.
pub(super) struct PanelOverlay<'a, 'b, M> {
    /// The panel's piece (the backdrop's mouse area, or the menu's
    /// panel).
    pub(super) content: &'b mut cosmic::Element<'a, M>,
    /// The piece's widget tree.
    pub(super) tree: &'b mut Tree,
    /// Where the piece sits in the viewport.
    pub(super) position: Point,
}

impl<'a, 'b, M> overlay::Overlay<M, cosmic::Theme, cosmic::Renderer> for PanelOverlay<'a, 'b, M> {
    fn layout(&mut self, renderer: &cosmic::iced::Renderer, bounds: Size) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(
                self.tree,
                renderer,
                &layout::Limits::new(Size::ZERO, bounds),
            )
            .move_to(self.position)
    }

    fn draw(
        &self,
        renderer: &mut cosmic::iced::Renderer,
        theme: &cosmic::Theme,
        style: &cosmic::iced::advanced::renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
    ) {
        // `layout` is this overlay's own node — the backdrop's.
        self.content.as_widget().draw(
            self.tree,
            renderer,
            theme,
            style,
            layout,
            cursor,
            &layout.bounds(),
        );
    }

    fn update(
        &mut self,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
    ) {
        self.content.as_widget_mut().update(
            self.tree,
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            &layout.bounds(),
        );
    }

    fn operate(
        &mut self,
        layout: Layout<'_>,
        renderer: &cosmic::iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(self.tree, layout, renderer, operation);
    }

    fn mouse_interaction(
        &self,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &cosmic::iced::Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            self.tree,
            layout,
            cursor,
            &layout.bounds(),
            renderer,
        )
    }
}

/// The panel chrome, shared (task 153): a title and a `×` close button
/// (task 082) over label/value rows, in the dark floating container.
/// The document-properties panel and the About panel both build
/// through it, so the two popups read alike. `close` is the message
/// the `×` reports (task 082) — the backdrop's own press reports its
/// own copy, built in [`popup_backdrop`].
pub(super) fn panel_chrome<'a, M: 'a + Clone>(
    title: &'a str,
    close_tooltip: &'a str,
    close: M,
    rows: Vec<(String, String)>,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    let mut column = Column::new().spacing(row_spacing());
    for (label, value) in rows {
        column = column.push(field(label, value));
    }
    panel_chrome_body(title, close_tooltip, close, column)
}

/// The chrome around `body` (task 158): the title and `×` header, the
/// gap, then the body — the container's padding, width, and class.
/// The document-properties and About panels build through
/// [`panel_chrome`]'s label/value rows; the chat settings dialog
/// (task 158) brings its own editable body, and shares the chrome so
/// the three popups read alike.
pub(super) fn panel_chrome_body<'a, M: 'a + Clone>(
    title: &'a str,
    close_tooltip: &'a str,
    close: M,
    body: Column<'a, M, cosmic::Theme, cosmic::Renderer>,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    // The header: the title on the left, the close button on the right.
    // The button's press is the primary close; the backdrop's press (the
    // panel's parent mouse area) is the secondary path.
    // The close is a complementary action, so it reads neutral
    // (secondary), not the accent (task 086).
    let header = Row::new()
        .push(text(title).size(PANEL_TITLE_SIZE))
        .push(Space::new().width(Length::Fill))
        .push(tooltip(
            button(text(CLOSE_GLYPH))
                .on_press(close)
                .class(cosmic::theme::iced::Button::Secondary),
            text(close_tooltip),
            Position::Top,
        ));
    // The header, then the body: the header's own gap separates it from
    // the first row, the body keeps its own spacing within.
    let content = Column::new()
        .push(header)
        .push(Space::new().height(header_spacing()))
        .push(body);
    Container::new(content)
        .padding(panel_padding())
        .width(Length::Fixed(PANEL_WIDTH))
        .class(pane_container(PANEL_COLOR))
}

/// The panel itself: the document's properties as label/value rows —
/// the chrome shared with the About panel (task 153). A missing value
/// shows a dash. The values are owned: the row's texts hold them, so
/// the panel needs no borrow of the properties.
fn panel<'a, M: 'a + Clone>(
    properties: &Properties,
    close: M,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    // The /Info fields, in order.
    let mut rows: Vec<(String, String)> = [
        ("Title", properties.title.as_deref()),
        ("Author", properties.author.as_deref()),
        ("Subject", properties.subject.as_deref()),
        ("Keywords", properties.keywords.as_deref()),
        ("Creator", properties.creator.as_deref()),
        ("Producer", properties.producer.as_deref()),
        ("Created", properties.created.as_deref()),
        ("Modified", properties.modified.as_deref()),
    ]
    .into_iter()
    .map(|(label, value)| (label.to_string(), value.unwrap_or(DASH).to_string()))
    .collect();
    rows.push(("Pages".to_string(), properties.page_count.to_string()));
    rows.push((
        "File size".to_string(),
        properties
            .file_size
            .map(format_size)
            .unwrap_or_else(|| DASH.to_string()),
    ));
    rows.push((
        "Page size".to_string(),
        properties
            .page_size
            .map(|(width, height)| format!("{width:.0} × {height:.0} pt"))
            .unwrap_or_else(|| DASH.to_string()),
    ));
    panel_chrome(PANEL_TITLE, CLOSE_TOOLTIP, close, rows)
}

/// One label/value row. The label is owned (task 153): the rows'
/// labels are built per view, so the row's texts hold them — the row
/// borrows nothing from the caller.
fn field<'a, M: 'a>(label: String, value: String) -> Row<'a, M, cosmic::Theme, cosmic::Renderer> {
    Row::new()
        .push(
            text(label)
                .size(LABEL_SIZE)
                .width(Length::Fixed(LABEL_WIDTH)),
        )
        .push(text(value))
        .spacing(row_spacing())
}

/// A byte count as a human size: `B`, `KB`, `MB`, or `GB`.
fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    if bytes < KB {
        format!("{bytes} B")
    } else if bytes < KB * KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else if bytes < KB * KB * KB {
        format!("{:.1} MB", bytes as f64 / (KB * KB) as f64)
    } else {
        format!("{:.1} GB", bytes as f64 / (KB * KB * KB) as f64)
    }
}

/// The placeholder for a missing value.
const DASH: &str = "—";
/// The panel's title (task 082).
const PANEL_TITLE: &str = "Document properties";
/// The panel's title's text size (task 082): the default, as the row's
/// values — the header's gap below it, not a larger size, marks it as
/// the heading.
const PANEL_TITLE_SIZE: f32 = 16.0;
/// The close button's glyph (task 082): the same `×` as the search's
/// close, so the two dismissals read alike.
const CLOSE_GLYPH: &str = "×";
/// The close button's tooltip (task 085): the `×` is icon-only, so the
/// tooltip names it.
const CLOSE_TOOLTIP: &str = "Close document properties";
/// The gap between the panel's header and its first row (task 082,
/// 098): the theme's `space_xs`.
fn header_spacing() -> f32 {
    cosmic::theme::spacing().space_xs as f32
}
/// The panel's width.
const PANEL_WIDTH: f32 = 360.0;
/// The panel's content padding (task 098): the theme's `space_xs`.
fn panel_padding() -> f32 {
    cosmic::theme::spacing().space_xs as f32
}
/// The panel's background: one step lighter than the pane, so the panel
/// reads as floating above it. Shared with the context menu's panel
/// (task 172), so the popups read alike.
pub(super) const PANEL_COLOR: Color = Color::from_rgb8(0x3a, 0x3a, 0x3a);
/// A row's label width: enough for "File size" at the label size.
/// Shared with the chat settings dialog's field rows (task 158), so
/// the panels' label columns line up alike.
pub(super) const LABEL_WIDTH: f32 = 90.0;
/// A row's label text size (shared, task 158).
pub(super) const LABEL_SIZE: f32 = 14.0;
/// A row's spacing (task 098): the theme's `space_xxxs` — the
/// density's smallest gap (shared, task 158).
pub(super) fn row_spacing() -> f32 {
    cosmic::theme::spacing().space_xxxs as f32
}

#[cfg(test)]
mod tests {
    use super::format_size;

    #[test]
    fn sizes_are_human() {
        assert_eq!(format_size(512), "512 B");
        assert_eq!(format_size(1235), "1.2 KB");
        assert_eq!(format_size(2_048_000), "2.0 MB");
        assert_eq!(format_size(3_221_225_472), "3.0 GB");
    }
}
