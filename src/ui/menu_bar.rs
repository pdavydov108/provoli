//! The top menu bar: the "File" menu (task 065; rebuilt in task 101
//! on libcosmic's in-window menu widget — the COSMIC header bar takes
//! it in task 102), search toggle, search field, next/previous result
//! buttons, and the jump-to-page field. (The left pane's mode tabs sit
//! at the top of the left pane, task 069; the search's result
//! indicator floats on the main pane while the search is open, task
//! 067.)

use std::path::{Path, PathBuf};

use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, IntoFragment};
use cosmic::iced::widget::text_input;
use cosmic::iced::widget::tooltip::Position;
use cosmic::iced::widget::{Container, Row, Space, TextInput, text, tooltip};
use cosmic::iced::{Alignment, Background, Color, Length};
use cosmic::widget::button::Catalog;
use cosmic::widget::menu::bar as cosmic_menu_bar;
use cosmic::widget::menu::{ItemWidth, Tree, menu_button, root};

use super::{App, HIGHLIGHT_COLOR, SearchStep, Zoom, pane_container};

/// The [`Id`](cosmic::iced::widget::Id) of the search field, used to command a
/// focus when the search opens.
pub fn search_field_id() -> cosmic::iced::widget::Id {
    cosmic::iced::widget::Id::new("search-field")
}

/// The [`Id`](cosmic::iced::widget::Id) of the jump-to-page field (task 060), used
/// to find it in the tests.
pub fn jump_field_id() -> cosmic::iced::widget::Id {
    cosmic::iced::widget::Id::new("jump-field")
}

/// The top menu bar: the "File" menu (task 065; task 099), the search
/// controls, and — right-aligned — the jump-to-page field. `on_open`
/// reports the file menu's "Open file…" entry; `on_recent` reports a
/// pressed recent entry; `on_properties` reports the file menu's
/// "Document properties…" entry (task 066); `on_zoom` reports the
/// file menu's zoom rows (task 099 moved them out of the bar; the
/// zooming itself is task 059's); `on_toggle` reports the search open
/// and close buttons;
/// `on_input` reports the field's text on every change; `on_step`
/// reports the next/previous result buttons; `on_case_sensitive`
/// reports the "Aa" match-case toggle's new state (task 071);
/// `on_jump_input` reports the jump-to-page field's text on every
/// change, and `on_jump_submit` its text when the user submits it
/// (task 060).
// One closure per interactive widget; bundling them would hide the
// wiring behind a struct the rest of the crate would not use.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
pub fn menu_bar<'a, M: 'a + 'static + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    let controls = if app.search().is_open() {
        open_search(
            app,
            on_open,
            on_recent,
            on_properties,
            on_zoom,
            on_toggle,
            on_input,
            on_step,
            on_case_sensitive,
            on_jump_input,
            on_jump_submit,
        )
    } else {
        closed_search(
            app,
            on_open,
            on_recent,
            on_properties,
            on_zoom,
            on_toggle,
            on_jump_input,
            on_jump_submit,
        )
    };
    Container::new(controls)
        .width(Length::Fill)
        .padding(BAR_PADDING)
        .class(pane_container(BAR_COLOR))
}

/// The "File" menu (task 065; rebuilt in task 101 on libcosmic's menu
/// widget, task 099): the "File" root at the bar's left end — COSMIC
/// Files' top-row convention — whose dropdown holds "Open file…", the
/// recent files (newest first) in a "Recents" folder that opens on
/// cursor hover (task 093), — while a document is open — "Document
/// properties…" (task 066), and the zoom rows (task 099 moved them
/// out of the bar). `on_open` reports "Open file…"; `on_recent`
/// reports a pressed recent entry; `on_properties` reports "Document
/// properties…"; `on_zoom` reports the zoom rows. The bar keeps its
/// open/close state in the widget tree (like iced_aw did), so the app
/// holds none; the widget's default close conditions give the
/// standard behavior — a press on an entry closes the menu, and
/// re-pressing the root toggles it.
///
/// The rows are built by hand on the cosmic `menu_button` geometry
/// (36 px tall, 16 across / 4 down padding, the label centered by the
/// row) instead of the widget's `items` helper: that helper routes
/// every press through a `MenuAction` (a `Copy` message type), and the
/// app's `Message` carries owned paths — so each row is a plain button
/// with its press message pre-built. The "Recents" folder is a
/// `Tree` with children: the widget detects submenus structurally
/// (`children` non-empty), so the hover-open gesture is unchanged.
fn file_menu<M: 'static + Clone>(
    app: &App,
    on_open: impl Fn() -> M,
    on_recent: impl Fn(PathBuf) -> M,
    on_properties: impl Fn() -> M,
    on_zoom: impl Fn(Zoom) -> M,
) -> cosmic::Element<'static, M> {
    let mut children: Vec<Tree<M>> =
        vec![file_menu_row::<M>(menu_label(OPEN_FILE_TEXT), on_open())];
    if !app.recents().is_empty() {
        children.push(menu_divider());
        // The callback takes the path by value, so each entry's
        // message is pre-built with its own copy of the PathBuf.
        let recents: Vec<Tree<M>> = app
            .recents()
            .iter()
            .map(|path| file_menu_row::<M>(menu_label(file_name(path)), on_recent(path.clone())))
            .collect();
        children.push(Tree::with_children(recents_row::<M>(), recents));
    }
    // Only with a document open: there is nothing to show otherwise.
    if app.document().is_some() {
        children.push(menu_divider());
        children.push(file_menu_row::<M>(
            menu_label(PROPERTIES_TEXT),
            on_properties(),
        ));
    }
    // The zoom group (task 099): the main pane's zoom controls moved
    // out of the bar into the menu. It is always present and always
    // last, so the leading divider is unconditional.
    children.extend(zoom_group_rows::<M>(on_zoom));
    // The root is the widget's own trigger button: the bar opens on a
    // press over it (its `update` handles the trigger), so it carries
    // no `on_press`.
    let file_root = Tree::with_children(
        cosmic::Element::from(root::<M, _>(FILE_MENU_LABEL)),
        children,
    );
    cosmic::Element::from(
        cosmic_menu_bar(vec![file_root]).item_width(ItemWidth::Uniform(FILE_MENU_WIDTH)),
    )
}

/// The zoom group's rows (task 099): the divider plus the main
/// pane's zoom rows — "Zoom in" / "Zoom out" / "Reset zoom to 100%" —
/// as flat rows in the menu. `on_zoom` reports a pressed row.
fn zoom_group_rows<M: 'static + Clone>(on_zoom: impl Fn(Zoom) -> M) -> Vec<Tree<M>> {
    vec![
        menu_divider(),
        file_menu_row::<M>(menu_label(ZOOM_IN_TEXT), on_zoom(Zoom::In)),
        file_menu_row::<M>(menu_label(ZOOM_OUT_TEXT), on_zoom(Zoom::Out)),
        file_menu_row::<M>(menu_label(ZOOM_RESET_TEXT), on_zoom(Zoom::Reset)),
    ]
}

/// A menu row's label (task 101): the label middle-ellipsizes, as the
/// cosmic menu's entries do, so a long recent file name stays on its
/// one row.
fn menu_label(
    content: impl IntoFragment<'static>,
) -> cosmic::iced::widget::Text<'static, cosmic::Theme, cosmic::Renderer> {
    text(content).ellipsize(Ellipsize::Middle(EllipsizeHeightLimit::Lines(1)))
}

/// One of the dropdown's rows (task 087): a button spanning the menu's
/// width on the cosmic `menu_button` geometry (36 px tall, 16 across /
/// 4 down padding, the label centered by the row) — the theme's
/// `MenuItem` class styles it, so no row style of our own (the iced_aw
/// styles task 101 replaced).
fn file_menu_row<M: 'static + Clone>(
    label: cosmic::iced::widget::Text<'static, cosmic::Theme, cosmic::Renderer>,
    on_press: M,
) -> Tree<M> {
    Tree::new(cosmic::Element::from(
        menu_button::<'static, M>(vec![cosmic::Element::from(label)]).on_press(on_press),
    ))
}

/// The "Recents" folder's row (task 093; task 101): the cosmic menu's
/// folder row — the label, a fill space, and the right-aligned
/// `pan-end-symbolic` submenu indicator (the widget's own icon
/// replacing the ▶ glyph), on the theme's `MenuFolder` class. It
/// carries no `on_press`: the widget opens the folder on cursor hover
/// (its submenus are structural — the row's `Tree` children), and a
/// click on it must not close the dropdown.
fn recents_row<M: 'static + Clone>() -> cosmic::Element<'static, M> {
    cosmic::Element::from(
        menu_button::<'static, M>(vec![
            cosmic::Element::from(text(RECENTS_TEXT)),
            cosmic::Element::from(Space::new().width(Length::Fill)),
            cosmic::Element::from(
                cosmic::widget::icon::from_name("pan-end-symbolic")
                    .icon()
                    .size(16),
            ),
        ])
        .class(cosmic::theme::Button::MenuFolder),
    )
}

/// The dropdown's divider between groups (task 087): the cosmic
/// menu's light horizontal rule, as the widget's own `Divider` items
/// render it.
fn menu_divider<M: 'static + Clone>() -> Tree<M> {
    Tree::new(cosmic::Element::from(
        cosmic::widget::divider::horizontal::light(),
    ))
}

/// The search's "Aa" match-case toggle (task 071): pressed, it reports
/// the flag's new state — case-insensitive while off. Highlighted while
/// matching distinguishes case, neutral while off: iced's `Toggler` would
/// show the state too, but its label is drawn, not a `Text` child, so the
/// UI tests could not find or press it. The highlight is the pane's
/// neutral chip, not the accent (task 086), so the Search toggle stays
/// the view's only accent action. The toggle is icon-only, so its tooltip
/// names it (task 085).
fn case_toggle<'a, M: 'a + 'static + Clone>(
    case_sensitive: bool,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
) -> cosmic::iced::widget::tooltip::Tooltip<'a, M, cosmic::Theme, cosmic::Renderer> {
    tooltip(
        cosmic::widget::button::standard(CASE_TOGGLE_LABEL)
            .on_press(on_case_sensitive(!case_sensitive))
            .class(case_toggle_class(case_sensitive)),
        text(CASE_TOGGLE_TOOLTIP),
        Position::Top,
    )
}

/// The "Aa" toggle's class (task 086; task 101): the cosmic standard
/// button, and — while case-matching is on — the same appearance with
/// the pane's highlight chip as its fill, the on/off signal without
/// the accent (task 086's "one accent action" rule).
fn case_toggle_class(case_sensitive: bool) -> cosmic::theme::Button {
    if !case_sensitive {
        return cosmic::theme::Button::Standard;
    }
    // The class's closures live on, boxed, after this function returns,
    // so the highlight is a plain function, not a captured closure.
    cosmic::theme::Button::Custom {
        active: Box::new(|focused, theme| {
            let mut style = theme.active(focused, false, &cosmic::theme::Button::Standard);
            case_toggle_highlight(&mut style);
            style
        }),
        disabled: Box::new(|theme| {
            let mut style = theme.disabled(&cosmic::theme::Button::Standard);
            case_toggle_highlight(&mut style);
            style
        }),
        hovered: Box::new(|focused, theme| {
            let mut style = theme.hovered(focused, false, &cosmic::theme::Button::Standard);
            case_toggle_highlight(&mut style);
            style
        }),
        pressed: Box::new(|focused, theme| {
            let mut style = theme.pressed(focused, false, &cosmic::theme::Button::Standard);
            case_toggle_highlight(&mut style);
            style
        }),
    }
}

/// The "Aa" toggle's on-state highlight: the pane's neutral chip as
/// the button's fill (the highlight is `Some`, overriding the
/// standard class's own fill).
fn case_toggle_highlight(style: &mut cosmic::widget::button::Style) {
    style.background = Some(Background::Color(HIGHLIGHT_COLOR));
}

/// The open search's field (task 100): a `TextInput` with the magnifier
/// as its leading icon — COSMIC Files' search, where the icon sits inside
/// the field's left end. The field keeps `search_field_id()` (the
/// on-open focus command targets it, task 011) and the bar's right
/// alignment (its `Aa` `‹` `›` `×` follow it; the jump field stays at the
/// very right). `on_input` reports the typed query on every change.
fn search_field<'a, M: 'a + Clone>(
    app: &'a App,
    on_input: impl Fn(String) -> M + 'a,
) -> TextInput<'a, M, cosmic::Theme, cosmic::Renderer> {
    // The theme carries the interface font (task 101): the icon's font
    // is the active theme's (the field's own text styles from it too —
    // iced's `default_font`, set by `cosmic::app::run`).
    let font = cosmic::font::default();
    TextInput::new(SEARCH_PLACEHOLDER, app.search().query())
        .font(font)
        .icon(text_input::Icon {
            font,
            code_point: SEARCH_ICON,
            size: None,
            spacing: SEARCH_ICON_SPACING,
            side: text_input::Side::Left,
        })
        .id(search_field_id())
        .width(SEARCH_FIELD_WIDTH)
        .on_input(on_input)
}

/// The menu bar's jump-to-page field (task 060): the current page over the
/// total, editable; submitting scrolls both panes to the typed page. The
/// value is `app.jump_field_text()` — what the user is typing, else the
/// scroll state's `"current / total"` — and `on_submit` is built from that
/// same value: iced 0.14's `on_submit` takes a pre-built message, so the
/// closure captures the displayed text at build time.
fn jump_field<'a, M: 'a + Clone>(
    app: &'a App,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> TextInput<'a, M, cosmic::Theme, cosmic::Renderer> {
    let value = app.jump_field_text();
    TextInput::new(JUMP_PLACEHOLDER, &value)
        // The theme carries the interface font (task 101); the field's
        // text styles from it.
        .font(cosmic::font::default())
        .id(jump_field_id())
        .width(JUMP_FIELD_WIDTH)
        .on_input(on_jump_input)
        .on_submit(on_jump_submit(value))
}

/// The bar while search is closed: the "File" menu (its zoom rows are
/// in the dropdown, task 099), and — right-aligned at the bar's right
/// end, COSMIC Files' top-row convention (task 100) — the magnifier
/// that opens the search and the jump-to-page field.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn closed_search<'a, M: 'a + 'static + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Row<'a, M, cosmic::Theme, cosmic::Renderer> {
    Row::new()
        .push(file_menu(app, on_open, on_recent, on_properties, on_zoom))
        // Right-aligned: the fill space takes the remaining width, so
        // the search and the jump field sit at the bar's right end —
        // COSMIC Files' top-row convention (task 100).
        .push(Space::new().width(Length::Fill))
        // The magnifier (task 100): COSMIC Files' search, at the bar's
        // right end. It is icon-only, so its tooltip names it (task
        // 085), and it reads neutral — the accent is now the focused
        // search field, not a button fill (task 086's "one accent
        // action" rule).
        .push(tooltip(
            cosmic::widget::button::text(SEARCH_ICON_LABEL).on_press(on_toggle()),
            text(SEARCH_ICON_TOOLTIP),
            Position::Top,
        ))
        .push(jump_field(app, on_jump_input, on_jump_submit))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Length::Fixed(BAR_HEIGHT))
}

/// The bar while search is open: the "File" menu (its zoom rows are in
/// the dropdown, task 099), and — right-aligned at the bar's right end
/// in place of the closed magnifier, growing left from it (COSMIC
/// Files' top-row convention, task 100) — the field (the magnifier as
/// its leading icon), the "Aa" match-case toggle (task 071), the
/// next/previous buttons, the button that closes it, and the
/// jump-to-page field. (The result indicator floats on the main pane
/// while the search is open, task 067.)
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn open_search<'a, M: 'a + 'static + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Row<'a, M, cosmic::Theme, cosmic::Renderer> {
    Row::new()
        .push(file_menu(app, on_open, on_recent, on_properties, on_zoom))
        // Right-aligned: the fill space takes the remaining width, so
        // the field and its controls sit at the bar's right end — in
        // place of the closed bar's magnifier, growing left from it
        // (COSMIC Files' top-row convention, task 100).
        .push(Space::new().width(Length::Fill))
        .push(search_field(app, on_input))
        .push(case_toggle(
            app.search().case_sensitive(),
            on_case_sensitive,
        ))
        // The result steps and the close are complementary actions, so
        // they read neutral (not the accent, task 086).
        .push(tooltip(
            cosmic::widget::button::text("‹").on_press(on_step(SearchStep::Previous)),
            text("Previous result"),
            Position::Top,
        ))
        .push(tooltip(
            cosmic::widget::button::text("›").on_press(on_step(SearchStep::Next)),
            text("Next result"),
            Position::Top,
        ))
        .push(tooltip(
            cosmic::widget::button::text("×").on_press(on_toggle()),
            text("Close search"),
            Position::Top,
        ))
        .push(jump_field(app, on_jump_input, on_jump_submit))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Length::Fixed(BAR_HEIGHT))
}

/// The file name of `path` (its last component), for the file menu's
/// recent entries and the window title (task 084); the whole path when
/// it has no name (the root).
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The bar's controls' height.
const BAR_HEIGHT: f32 = 40.0;
/// The bar's padding.
const BAR_PADDING: f32 = 10.0;
/// The bar's total height: the controls plus the padding — the
/// properties popup's panel (task 066) anchors below it.
pub const MENU_BAR_TOTAL_HEIGHT: Length = Length::Fixed(BAR_HEIGHT + 2.0 * BAR_PADDING);
const BAR_COLOR: Color = Color::from_rgb8(0x2e, 0x2e, 0x2e);
/// The file menu's trigger label (task 099): the "File" text label,
/// replacing the ⋮ icon (task 065) — COSMIC Files' top-row convention.
/// The cosmic menu's root button styles it (the `MenuRoot` class), so
/// it needs no ink nudge or tooltip of its own.
const FILE_MENU_LABEL: &str = "File";
/// The "Open file…" entry's text (task 065).
const OPEN_FILE_TEXT: &str = "Open file…";
/// The "Document properties…" entry's text (task 066).
const PROPERTIES_TEXT: &str = "Document properties…";
/// The zoom rows' text (task 099): the main pane's zoom controls, moved
/// out of the bar into the menu as flat rows.
const ZOOM_IN_TEXT: &str = "Zoom in";
const ZOOM_OUT_TEXT: &str = "Zoom out";
const ZOOM_RESET_TEXT: &str = "Reset zoom to 100%";
/// The recents folder's row text (task 093).
const RECENTS_TEXT: &str = "Recents";
/// The file menu's dropdown width: wide enough for "Reset zoom to 100%"
/// and the long recent file names the rows middle-ellipsize within.
const FILE_MENU_WIDTH: u16 = 200;
/// The search's magnifier glyph (task 100): the bar's closed-state icon
/// and the open field's leading icon — COSMIC's symbolic search icon.
/// U+1F50D renders monochrome on the reference system (fontdb picks
/// `Noto Sans Symbols2` over `Noto Color Emoji`), so it reads like the
/// established Unicode-glyph convention (the ★, ▶ precedent); the
/// colored U+1F50E draws as an emoji and is rejected.
const SEARCH_ICON: char = '\u{1F50D}';
/// The magnifier as the bar's closed-state button's label (the cosmic
/// button's label is a string, not a glyph).
const SEARCH_ICON_LABEL: &str = "\u{1F50D}";
/// The open field's magnifier icon's spacing from the typed text
/// (task 100).
const SEARCH_ICON_SPACING: f32 = 8.0;
/// The magnifier button's tooltip (task 085): the icon is glyph-only, so
/// the tooltip names it.
const SEARCH_ICON_TOOLTIP: &str = "Search in document";
const SEARCH_FIELD_WIDTH: Length = Length::Fixed(200.0);
const SEARCH_PLACEHOLDER: &str = "Search…";
/// The search's match-case toggle's label (task 071): highlighted while
/// matching distinguishes case.
const CASE_TOGGLE_LABEL: &str = "Aa";
/// The toggle's tooltip (task 085): the "Aa" is icon-only, so the
/// tooltip names it.
const CASE_TOGGLE_TOOLTIP: &str = "Toggle case sensitivity";
/// The jump-to-page field's width (task 060): wide enough for
/// `"current / total"` at a realistic total.
const JUMP_FIELD_WIDTH: Length = Length::Fixed(120.0);
/// The jump-to-page field's placeholder (task 082): guidance, not the
/// literal template of the mirror the field shows with a document open
/// ("current / total").
const JUMP_PLACEHOLDER: &str = "Go to page…";

#[cfg(test)]
mod tests {
    use super::{file_name, jump_field_id, search_field_id};
    use std::path::Path;

    #[test]
    fn file_name_is_the_last_component() {
        assert_eq!(file_name(Path::new("/home/user/doc.pdf")), "doc.pdf");
        assert_eq!(file_name(Path::new("doc.pdf")), "doc.pdf");
        // No file name (the root): the whole path.
        assert_eq!(file_name(Path::new("/")), "/");
    }

    #[test]
    fn search_field_id_is_stable() {
        // The focus command targets this exact id: repeated calls must
        // return the same id, or focus-on-open would miss the field.
        assert_eq!(search_field_id(), search_field_id());
    }

    #[test]
    fn jump_field_id_is_stable() {
        // The tests find the field by this exact id: repeated calls must
        // return the same id.
        assert_eq!(jump_field_id(), jump_field_id());
    }
}
