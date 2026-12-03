//! The top menu bar: the three-dots file menu (task 065), zoom buttons,
//! search toggle, search field, next/previous result buttons, and the
//! jump-to-page field. (The left pane's mode tabs sit at the top of the
//! left pane, task 069; the search's result indicator floats on the main
//! pane while the search is open, task 067.)

use std::path::{Path, PathBuf};

use iced::widget::button::Style as ButtonStyle;
use iced::widget::tooltip::Position;
use iced::widget::{Button, Container, Row, Space, TextInput, button, container, text, tooltip};
use iced::{Alignment, Background, Color, Length};
use iced_aw::menu::{Item, Menu, MenuBar};

use super::{App, SearchStep, Zoom, pane_style};

/// The [`Id`](iced::widget::Id) of the search field, used to command a
/// focus when the search opens.
pub fn search_field_id() -> iced::widget::Id {
    iced::widget::Id::new("search-field")
}

/// The [`Id`](iced::widget::Id) of the jump-to-page field (task 060), used
/// to find it in the tests.
pub fn jump_field_id() -> iced::widget::Id {
    iced::widget::Id::new("jump-field")
}

/// The top menu bar: the three-dots file menu (task 065), the zoom
/// buttons, the search controls, and — right-aligned — the
/// jump-to-page field. `zoom` is the main pane's current scale, shown as
/// the zoom cluster's scale label (task 083); `on_open` reports the file
/// menu's "Open file…" entry; `on_recent` reports a pressed recent
/// entry; `on_properties` reports the file menu's "Document
/// properties…" entry (task 066); `on_zoom` reports the main pane's
/// `+`/`−`/scale buttons (task 059); `on_toggle` reports the search open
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
pub fn menu_bar<'a, M: 'a + Clone>(
    app: &'a App,
    zoom: f32,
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
) -> Container<'a, M> {
    let controls = if app.search().is_open() {
        open_search(
            app,
            zoom,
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
            zoom,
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
        .style(|_| pane_style(BAR_COLOR))
}

/// The three-dots file menu (task 065): the ⋮ trigger in the top-left,
/// whose dropdown holds "Open file…", the recent files (newest first),
/// and — while a document is open — "Document properties…" (task 066).
/// `on_open` reports "Open file…"; `on_recent` reports a pressed recent
/// entry; `on_properties` reports "Document properties…". The bar keeps
/// its open/close state in the widget tree (iced_aw 0.14), so the app
/// holds none; `close_on_item_click(true)` on both levels gives the
/// standard behavior — a press on an entry closes the menu, and
/// re-pressing the trigger toggles it.
fn file_menu<'a, M: 'a + Clone>(
    app: &'a App,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
) -> MenuBar<'a, M, iced::Theme, iced::Renderer> {
    let mut items = vec![Item::new(
        button(text(OPEN_FILE_TEXT))
            .on_press(on_open())
            .width(Length::Fill),
    )];
    // The callback takes the path by value, so each entry's message is
    // pre-built with its own copy of the PathBuf.
    for path in app.recents() {
        items.push(Item::new(
            button(text(file_name(path)))
                .on_press(on_recent(path.clone()))
                .width(Length::Fill),
        ));
    }
    // Only with a document open: there is nothing to show otherwise.
    if app.document().is_some() {
        items.push(Item::new(
            button(text(PROPERTIES_TEXT))
                .on_press(on_properties())
                .width(Length::Fill),
        ));
    }
    // The trigger is plain text, not a button: a button without `on_press`
    // renders disabled, and the bar itself handles the trigger's press.
    // The bar's background (its default style) is the trigger's chrome.
    // The trigger is icon-only, so its tooltip names it (task 085).
    MenuBar::new(vec![Item::with_menu(
        tooltip(
            container(text(DOTS).size(DOTS_SIZE)).padding(DOTS_PADDING),
            text(DOTS_TOOLTIP),
            Position::Top,
        ),
        Menu::new(items)
            .width(FILE_MENU_WIDTH)
            .spacing(FILE_MENU_SPACING)
            .close_on_item_click(true),
    )])
    .close_on_item_click(true)
}

/// The search's "Aa" match-case toggle (task 071): pressed, it reports
/// the flag's new state — case-insensitive while off. Highlighted while
/// matching distinguishes case, neutral while off: iced's `Toggler` would
/// show the state too, but its label is drawn, not a `Text` child, so the
/// UI tests could not find or press it. The highlight is the pane's
/// neutral chip, not the accent (task 086), so the Search toggle stays
/// the view's only accent action. The toggle is icon-only, so its tooltip
/// names it (task 085).
fn case_toggle<'a, M: 'a + Clone>(
    case_sensitive: bool,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
) -> iced::widget::tooltip::Tooltip<'a, M, iced::Theme, iced::Renderer> {
    tooltip(
        Button::new(text(CASE_TOGGLE_LABEL))
            .on_press(on_case_sensitive(!case_sensitive))
            .style(move |theme, status| case_toggle_style(case_sensitive, theme, status)),
        text(CASE_TOGGLE_TOOLTIP),
        Position::Top,
    )
}

/// The "Aa" toggle's style (task 086): a neutral (secondary) button, not
/// the accent. It keeps task 071's on/off signal without the accent —
/// while case-matching is on, the secondary base carries the pane's
/// highlight chip, so the toggle reads engaged; while off, it is plain
/// secondary.
fn case_toggle_style(
    case_sensitive: bool,
    theme: &iced::Theme,
    status: iced::widget::button::Status,
) -> ButtonStyle {
    let base = iced::widget::button::secondary(theme, status);
    if case_sensitive {
        ButtonStyle {
            background: Some(Background::Color(super::HIGHLIGHT_COLOR)),
            ..base
        }
    } else {
        base
    }
}

/// The main pane's zoom buttons (task 059): `+` grows the scale by a
/// step, `−` shrinks it, and the third button resets it. The third
/// button's label is the current scale as a whole percentage (task 083) —
/// `200%` at the default, `225%` after a zoom-in — so the scale is no
/// longer invisible; pressing it keeps the reset behavior. The left pane
/// never zooms.
fn zoom_buttons<'a, M: 'a + Clone>(zoom: f32, on_zoom: impl Fn(Zoom) -> M + 'a) -> Row<'a, M> {
    // The scale is always a whole multiple of 25 % (step 0.25, min 0.5),
    // so no rounding is needed. The buttons are icon-only, so their
    // tooltips name them (task 085); zooming is a complementary action, so
    // they read neutral (secondary), not the accent (task 086).
    Row::new()
        .push(tooltip(
            button(text("+"))
                .on_press(on_zoom(Zoom::In))
                .style(iced::widget::button::secondary),
            text("Zoom in"),
            Position::Top,
        ))
        .push(tooltip(
            button(text("−"))
                .on_press(on_zoom(Zoom::Out))
                .style(iced::widget::button::secondary),
            text("Zoom out"),
            Position::Top,
        ))
        .push(tooltip(
            button(text(format!("{:.0}%", zoom * 100.0)))
                .on_press(on_zoom(Zoom::Reset))
                .style(iced::widget::button::secondary),
            text("Reset zoom to 100%"),
            Position::Top,
        ))
        .spacing(10)
        .align_y(Alignment::Center)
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
) -> TextInput<'a, M> {
    let value = app.jump_field_text();
    TextInput::new(JUMP_PLACEHOLDER, &value)
        .id(jump_field_id())
        .width(JUMP_FIELD_WIDTH)
        .on_input(on_jump_input)
        .on_submit(on_jump_submit(value))
}

/// The bar while search is closed: the three-dots file menu, the zoom
/// buttons, the button that opens the search, and — right-aligned — the
/// jump-to-page field.
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn closed_search<'a, M: 'a + Clone>(
    app: &'a App,
    zoom: f32,
    on_open: impl Fn() -> M + 'a,
    on_recent: impl Fn(PathBuf) -> M + 'a,
    on_properties: impl Fn() -> M + 'a,
    on_zoom: impl Fn(Zoom) -> M + 'a,
    on_toggle: impl Fn() -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Row<'a, M> {
    Row::new()
        .push(file_menu(app, on_open, on_recent, on_properties))
        .push(zoom_buttons(zoom, on_zoom))
        .push(tooltip(
            button(text("Search")).on_press(on_toggle()),
            text("Search in document"),
            Position::Top,
        ))
        // Right-aligned: the fill space takes the remaining width.
        .push(Space::new().width(Length::Fill))
        .push(jump_field(app, on_jump_input, on_jump_submit))
        .spacing(10)
        .align_y(Alignment::Center)
        .height(Length::Fixed(BAR_HEIGHT))
}

/// The bar while search is open: the three-dots file menu, the zoom
/// buttons, the field, the "Aa" match-case toggle (task 071), the
/// next/previous buttons, the button that closes it, and —
/// right-aligned — the jump-to-page field. (The result indicator floats
/// on the main pane while the search is open, task 067.)
#[allow(
    clippy::too_many_arguments,
    reason = "one closure per interactive widget"
)]
fn open_search<'a, M: 'a + Clone>(
    app: &'a App,
    zoom: f32,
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
) -> Row<'a, M> {
    Row::new()
        .push(file_menu(app, on_open, on_recent, on_properties))
        .push(zoom_buttons(zoom, on_zoom))
        .push(
            TextInput::new(SEARCH_PLACEHOLDER, app.search().query())
                .id(search_field_id())
                .width(SEARCH_FIELD_WIDTH)
                .on_input(on_input),
        )
        .push(case_toggle(
            app.search().case_sensitive(),
            on_case_sensitive,
        ))
        // The result steps and the close are complementary actions, so
        // they read neutral (secondary), not the accent (task 086).
        .push(tooltip(
            button(text("‹"))
                .on_press(on_step(SearchStep::Previous))
                .style(iced::widget::button::secondary),
            text("Previous result"),
            Position::Top,
        ))
        .push(tooltip(
            button(text("›"))
                .on_press(on_step(SearchStep::Next))
                .style(iced::widget::button::secondary),
            text("Next result"),
            Position::Top,
        ))
        .push(tooltip(
            button(text("×"))
                .on_press(on_toggle())
                .style(iced::widget::button::secondary),
            text("Close search"),
            Position::Top,
        ))
        // Right-aligned: the fill space takes the remaining width.
        .push(Space::new().width(Length::Fill))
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
/// The file menu's trigger glyph (task 065).
const DOTS: &str = "⋮";
/// The trigger glyph's text size: larger than the bar's default so the
/// dots read as a button.
const DOTS_SIZE: f32 = 20.0;
/// The trigger's padding: the clickable ⋮ zone; the bar's background (its
/// default style) spans it as the trigger's button chrome.
const DOTS_PADDING: [f32; 2] = [14.0, 6.0];
/// The trigger's tooltip (task 085): the dots are icon-only, so the
/// tooltip names them.
const DOTS_TOOLTIP: &str = "File menu";
/// The "Open file…" entry's text (task 065).
const OPEN_FILE_TEXT: &str = "Open file…";
/// The "Document properties…" entry's text (task 066).
const PROPERTIES_TEXT: &str = "Document properties…";
/// The file menu's dropdown width (task 065): the `Menu`'s default
/// (`Length::Fill`) resolves against the viewport in a vertical menu,
/// spanning nearly the whole window.
const FILE_MENU_WIDTH: f32 = 200.0;
/// The file menu's dropdown item spacing.
const FILE_MENU_SPACING: f32 = 5.0;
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
