//! The COSMIC header's content (task 102; task 101's in-content bar,
//! repurposed): the search toggle, the search field, the next/previous
//! result buttons, and the jump-to-page field — the header's end region,
//! built by [`header_end`] for the `Application` impl. The header's start
//! region (the File menu) is built in `app.rs` on the header's own
//! action type. (The left pane's mode tabs sit at the top of the left
//! pane, task 069; the search's result indicator floats on the main pane
//! while the search is open, task 067.)

use std::path::Path;

use cosmic::Apply;
use cosmic::iced::widget::tooltip::Position;
use cosmic::iced::widget::{TextInput, text, tooltip};
use cosmic::iced::{Background, Length};
use cosmic::widget::button::Catalog;

use super::{App, HIGHLIGHT_COLOR, SearchStep};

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

/// The COSMIC header's end region (task 102): the search's magnifier —
/// or, while the search is open, the field (the magnifier as its leading
/// icon) with the "Aa" match-case toggle (task 071), the next/previous
/// result buttons, and the close button — then the jump-to-page field,
/// at the header's right end (task 100's convention; the header packs
/// its `end` elements right, so the open field sits in place of the
/// closed magnifier and grows left from it, the header's own spacing
/// between the elements). The File menu's zoom rows are in the header's
/// start region (task 099). `on_toggle` reports the search open and
/// close buttons; `on_input` reports the field's text on every change;
/// `on_step` reports the next/previous result buttons;
/// `on_case_sensitive` reports the "Aa" match-case toggle's new state
/// (task 071); `on_jump_input` reports the jump-to-page field's text on
/// every change, and `on_jump_submit` its text when the user submits it
/// (task 060).
pub fn header_end<'a, M: 'a + 'static + Clone>(
    app: &'a App,
    on_toggle: impl Fn() -> M + 'a,
    on_input: impl Fn(String) -> M + 'a,
    on_step: impl Fn(SearchStep) -> M + 'a,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> Vec<cosmic::Element<'a, M>> {
    let mut elements = Vec::new();
    if app.search().is_open() {
        elements.push(cosmic::Element::from(search_field(app, on_input)));
        elements.push(cosmic::Element::from(case_toggle(
            app.search().case_sensitive(),
            on_case_sensitive,
        )));
        // The result steps and the close are complementary actions, so
        // they read neutral (not the accent, task 086).
        elements.push(cosmic::Element::from(tooltip(
            cosmic::widget::button::text("‹").on_press(on_step(SearchStep::Previous)),
            text("Previous result"),
            Position::Top,
        )));
        elements.push(cosmic::Element::from(tooltip(
            cosmic::widget::button::text("›").on_press(on_step(SearchStep::Next)),
            text("Next result"),
            Position::Top,
        )));
        elements.push(cosmic::Element::from(tooltip(
            cosmic::widget::button::text("×").on_press(on_toggle()),
            text("Close search"),
            Position::Top,
        )));
    } else {
        // The magnifier (task 100; the real icon, task 102): COSMIC
        // Files' search, at the bar's right end — the platform's own
        // symbolic search icon in an icon button, which follows the
        // theme (task 100's U+1F50D stand-in is gone: the platform
        // now provides the icon itself). It is icon-only, so its
        // tooltip names it (task 085), and it reads neutral — the
        // accent is the focused search field, not a button fill (task
        // 086's "one accent action" rule).
        elements.push(cosmic::Element::from(
            cosmic::widget::button::icon(search_icon())
                .on_press(on_toggle())
                .tooltip(SEARCH_ICON_TOOLTIP),
        ));
    }
    elements.push(cosmic::Element::from(jump_field(
        app,
        on_jump_input,
        on_jump_submit,
    )));
    elements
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

/// The open search's field (task 100; the icon follows the theme now,
/// task 102): the platform's `TextInput` — it alone carries a leading
/// icon — with the symbolic search icon inside the field's left end
/// (the pinned `text_input::search_input`'s own convention: the 16 px
/// icon in a container with 8 px padding). The field keeps
/// `search_field_id()` (the on-open focus command targets it, task
/// 011) and the header's right alignment (its `Aa` `‹` `›` `×` follow
/// it; the jump field stays at the very right). `on_input` reports the
/// typed query on every change.
fn search_field<'a, M: 'a + 'static + Clone>(
    app: &'a App,
    on_input: impl Fn(String) -> M + 'a,
) -> cosmic::widget::text_input::TextInput<'a, M> {
    cosmic::widget::text_input::TextInput::new(SEARCH_PLACEHOLDER, app.search().query())
        .font(cosmic::font::default())
        .leading_icon(
            search_icon()
                .size(SEARCH_ICON_SIZE)
                .apply(cosmic::widget::container)
                .padding(SEARCH_ICON_PADDING)
                .into(),
        )
        .id(search_field_id())
        .width(SEARCH_FIELD_WIDTH)
        .on_input(on_input)
}

/// The header's jump-to-page field (task 060): the current page over the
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

/// The file name of `path` (its last component), for the file menu's
/// recent entries and the window title (task 084); the whole path when
/// it has no name (the root).
pub(crate) fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The header File menu's trigger label (task 102; task 101; task 099):
/// the "File" text label — COSMIC Files' top-row convention. The cosmic
/// menu's root button styles it (the `MenuRoot` class), so it needs no
/// ink nudge or tooltip of its own.
pub const FILE_MENU_LABEL: &str = "File";
/// The "Open file…" entry's text (task 065).
pub const OPEN_FILE_TEXT: &str = "Open file…";
/// The "Document properties…" entry's text (task 066).
pub const PROPERTIES_TEXT: &str = "Document properties…";
/// The zoom rows' text (task 099): the main pane's zoom controls, in the
/// menu as flat rows.
pub const ZOOM_IN_TEXT: &str = "Zoom in";
pub const ZOOM_OUT_TEXT: &str = "Zoom out";
pub const ZOOM_RESET_TEXT: &str = "Reset zoom to 100%";
/// The recents folder's row text (task 093).
pub const RECENTS_TEXT: &str = "Recents";
/// The file menu's dropdown width: wide enough for "Reset zoom to 100%"
/// and the long recent file names the rows middle-ellipsize within.
pub const FILE_MENU_WIDTH: u16 = 200;
/// The search's magnifier (task 102): the COSMIC symbolic XDG icon —
/// the platform's real search icon, resolved against the system's icon
/// theme and following its color (task 100's U+1F50D stand-in is gone:
/// the headless renderer drew it in a color no theme chose).
const SEARCH_ICON_NAME: &str = "system-search-symbolic";
/// The open field's magnifier's size (task 102; the pinned
/// `text_input::search_input`'s convention).
const SEARCH_ICON_SIZE: u16 = 16;
/// The open field's magnifier's padding from the field's edge (task
/// 102; the pinned `text_input::search_input`'s convention).
const SEARCH_ICON_PADDING: u16 = 8;
/// The magnifier button's tooltip (task 085): the button is icon-only,
/// so the tooltip names it.
const SEARCH_ICON_TOOLTIP: &str = "Search in document";

/// The header's search icon (task 102): the symbolic XDG icon named
/// `SEARCH_ICON_NAME` — the lookup follows the active icon theme, so
/// the icon's ink is the theme's, not ours.
fn search_icon() -> cosmic::widget::icon::Named {
    cosmic::widget::icon::from_name(SEARCH_ICON_NAME)
}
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
