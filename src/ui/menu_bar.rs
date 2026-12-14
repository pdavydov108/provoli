//! The COSMIC header's content (task 102; task 101's in-content bar,
//! repurposed): the search toggle, the search field, the next/previous
//! result buttons, and the jump-to-page field — the header's end region,
//! built by [`header_end`] for the `Application` impl. The header's start
//! region (the File and View menus, task 134) is built in `app.rs` on
//! the header's own action type. (The left pane's mode tabs sit at the
//! top of the left pane, task 069; the search's result indicator floats
//! on the main pane while the search is open, task 067.)

use std::path::Path;

use cosmic::iced::widget::{Container, Row, Stack, TextInput, text};
use cosmic::iced::{Background, Length};
use cosmic::widget::button::Catalog;

use super::{App, HIGHLIGHT_COLOR, SearchStep, frost_aware};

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

/// The [`Id`](cosmic::iced::widget::Id) of the search's magnifier
/// button, used to find it in the tests (task 118): the icon itself
/// reports no candidate to the simulator, but the button's does —
/// carrying this id.
pub fn magnifier_button_id() -> cosmic::iced::widget::Id {
    cosmic::iced::widget::Id::new("magnifier-button")
}

/// The COSMIC header's end region (task 102): the search's magnifier —
/// or, while the search is open, the field (the magnifier as a passive
/// overlay, task 106) with the "Aa" match-case toggle (task 071), the
/// next/previous result buttons, and the close button — then the
/// jump-to-page field: the editable page input beside its static
/// `" / total"` suffix (task 111), only while a document is open
/// (task 114 — without one the right end is just the magnifier),
/// at the header's right end (task 100's convention; the header packs
/// its `end` elements right, so the open field sits in place of the
/// closed magnifier and grows left from it, the header's own spacing
/// between the elements). The zoom rows are in the header's View menu
/// (task 134). `on_toggle` reports the search open and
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
        elements.push(search_field(app, on_input));
        elements.push(case_toggle(
            app.search().case_sensitive(),
            on_case_sensitive,
        ));
        // The result steps and the close are complementary actions, so
        // they read neutral (not the accent, task 086). They carry no
        // tooltips (task 110): the header has no room above, so the
        // tooltip would land on the button and steal its hover.
        elements.push(cosmic::Element::from(
            cosmic::widget::button::text("‹").on_press(on_step(SearchStep::Previous)),
        ));
        elements.push(cosmic::Element::from(
            cosmic::widget::button::text("›").on_press(on_step(SearchStep::Next)),
        ));
        elements.push(cosmic::Element::from(
            cosmic::widget::button::text("×").on_press(on_toggle()),
        ));
    } else {
        // The magnifier (task 100; the real icon, task 102): COSMIC
        // Files' search, at the bar's right end — the platform's own
        // symbolic search icon in an icon button, which follows the
        // theme (task 100's U+1F50D stand-in is gone: the platform
        // now provides the icon itself). It reads neutral — the accent
        // is the focused search field, not a button fill (task 086's
        // "one accent action" rule) — and, like COSMIC Files' own
        // search, it carries no tooltip (task 110). The id lets the
        // tests' simulator find it (task 118).
        elements.push(cosmic::Element::from(
            cosmic::widget::button::icon(search_icon())
                .id(magnifier_button_id())
                .on_press(on_toggle()),
        ));
    }
    // The jump field is absent while no document is open (task 114),
    // and for a book (task 203): with nothing to jump to — or no page
    // numbering a book can honestly show — its right end is just the
    // magnifier.
    if let Some(total) = app.page_total() {
        elements.push(jump_field(app, total, on_jump_input, on_jump_submit));
    }
    elements
}

/// The search's "Aa" match-case toggle (task 071): pressed, it reports
/// the flag's new state — case-insensitive while off. Highlighted while
/// matching distinguishes case, neutral while off: iced's `Toggler` would
/// show the state too, but its label is drawn, not a `Text` child, so the
/// UI tests could not find or press it. The highlight is the pane's
/// neutral chip, not the accent (task 086), so the Search toggle stays
/// the view's only accent action. Like the rest of the search's
/// controls, it carries no tooltip (task 110).
fn case_toggle<'a, M: 'a + 'static + Clone>(
    case_sensitive: bool,
    on_case_sensitive: impl Fn(bool) -> M + 'a,
) -> cosmic::Element<'a, M> {
    cosmic::Element::from(
        cosmic::widget::button::standard(CASE_TOGGLE_LABEL)
            .on_press(on_case_sensitive(!case_sensitive))
            .class(case_toggle_class(case_sensitive)),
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
            case_toggle_highlight(theme, &mut style);
            style
        }),
        disabled: Box::new(|theme| {
            let mut style = theme.disabled(&cosmic::theme::Button::Standard);
            case_toggle_highlight(theme, &mut style);
            style
        }),
        hovered: Box::new(|focused, theme| {
            let mut style = theme.hovered(focused, false, &cosmic::theme::Button::Standard);
            case_toggle_highlight(theme, &mut style);
            style
        }),
        pressed: Box::new(|focused, theme| {
            let mut style = theme.pressed(focused, false, &cosmic::theme::Button::Standard);
            case_toggle_highlight(theme, &mut style);
            style
        }),
    }
}

/// The "Aa" toggle's on-state highlight: the pane's neutral chip as
/// the button's fill (the highlight is `Some`, overriding the
/// standard class's own fill). The fill is frost-aware (task 127):
/// the toggle sits in the header, so it frosts with the theme chrome.
fn case_toggle_highlight(theme: &cosmic::theme::Theme, style: &mut cosmic::widget::button::Style) {
    style.background = Some(Background::Color(frost_aware(theme, HIGHLIGHT_COLOR)));
}

/// The open search's field (task 100; the icon follows the theme,
/// task 102; the placeholder, task 106): the platform's `TextInput`,
/// styled with the platform's own `Search` class. The field keeps
/// `search_field_id()` (the on-open focus command targets it, task
/// 011) and the header's right alignment (its `Aa` `‹` `›` `×` follow
/// it; the jump field stays at the very right). `on_input` reports the
/// typed query on every change.
///
/// The magnifier is drawn as a passive overlay
/// (`search_icon_overlay`), not the widget's `leading_icon`: the icon
/// forces the field's intrinsic height to 48 px, but the header only
/// offers 32 px, so the vendored widget clamps the field's box yet
/// leaves its children at the 48 px positions — stranding the typed
/// text, the cursor and the icon below the frame's center. Without a
/// leading icon the widget re-centers its text under the clamp, and the
/// field's left padding (`SEARCH_TEXT_LEFT_PADDING`) reserves the space
/// the overlaid magnifier occupies.
///
/// The platform widget hard-codes its placeholder's alignment to the
/// left (no setter or appearance field), so the field's own placeholder
/// is empty and, while the query is empty, a centered stand-in is
/// layered over it: [`search_placeholder_overlay`].
fn search_field<'a, M: 'a + 'static + Clone>(
    app: &'a App,
    on_input: impl Fn(String) -> M + 'a,
) -> cosmic::Element<'a, M> {
    let spacing = cosmic::theme::spacing().space_xxs as f32;
    let field = cosmic::widget::text_input::TextInput::new("", app.search().query())
        .font(cosmic::font::default())
        .padding(cosmic::iced::Padding {
            top: spacing,
            right: spacing,
            bottom: spacing,
            left: SEARCH_TEXT_LEFT_PADDING,
        })
        .id(search_field_id())
        .width(SEARCH_FIELD_WIDTH)
        .style(cosmic::theme::TextInput::Search)
        .on_input(on_input);
    let mut layers = vec![cosmic::Element::from(field)];
    layers.push(search_icon_overlay().into());
    if app.search().query().is_empty() {
        layers.push(search_placeholder_overlay().into());
    }
    cosmic::Element::from(Stack::with_children(layers))
}

/// The search field's magnifier (task 106): drawn as a passive overlay
/// layer, not the widget's `leading_icon` — see `search_field` for why.
/// It sits `SEARCH_ICON_X` from the field's left edge, vertically
/// centered in the frame: a fill layer aligned left and centered
/// vertically, so it tracks the field's height. It captures no events,
/// so the mouse and keyboard still reach the field below it.
fn search_icon_overlay<'a, M: 'a + 'static>() -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    Container::new(search_icon().size(SEARCH_ICON_SIZE))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_y(Length::Fill)
        .padding(cosmic::iced::padding::left(SEARCH_ICON_X))
}

/// The search field's centered placeholder stand-in (task 106): while
/// the query is empty, `SEARCH_PLACEHOLDER` centered in the field —
/// the theme's own placeholder color for the field's `Search` class at
/// the field's font size, the `empty_hint` pattern (task 081). A fill
/// layer: it captures no events, so the mouse and keyboard still reach
/// the field below it.
fn search_placeholder_overlay<'a, M: 'a>() -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    Container::new(
        text(SEARCH_PLACEHOLDER)
            .font(cosmic::font::default())
            .size(SEARCH_FIELD_TEXT_SIZE)
            .class(cosmic::theme::Text::Color(search_placeholder_color())),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .center_x(Length::Fill)
    .center_y(Length::Fill)
}

/// The stand-in's color: the theme's placeholder color for the field's
/// own `Search` class — the value the platform widget itself would
/// draw the placeholder in (identical across its states), so the
/// stand-in matches it exactly.
fn search_placeholder_color() -> cosmic::iced::Color {
    // Fully-qualified on purpose: the module's `button::Catalog`
    // import defines `active`/`hovered`/… methods of the same names
    // for `Theme`, and a trait import (at any scope) would make the
    // call ambiguous.
    cosmic::widget::text_input::StyleSheet::active(
        &cosmic::theme::active(),
        &cosmic::theme::TextInput::Search,
    )
    .placeholder_color
}

/// The field's text size: the renderer's default (the field sets none),
/// which the field's typed text — and this stand-in, matching it — render
/// at. It mirrors the app's `default_text_size` (`14.0`,
/// `cosmic::app::Settings::default()`): keep the two in sync if the
/// app's default changes, or the stand-in drifts from the typed text.
const SEARCH_FIELD_TEXT_SIZE: f32 = 14.0;

/// The header's jump-to-page field (task 060; task 111's split): a
/// narrow `TextInput` — the current page, editable; submitting scrolls
/// both panes to the typed page — beside a static `" / total"` suffix
/// (task 111: the total is plain text, impossible to type over). The
/// input's value is `app.jump_field_text()` — what the user is typing,
/// else the mirrored current page — and `on_submit` is built from that
/// same value: the vendored iced's `on_submit` takes a pre-built
/// message, so the closure captures the displayed text at build time.
/// `header_end` builds it only while a document is open (`total` from
/// `app.page_total()`, task 114) — and never for a book (task 203:
/// `page_total` is `None` for one; the gate's comment above); without
/// one the header's right end is just the magnifier.
fn jump_field<'a, M: 'a + Clone>(
    app: &'a App,
    total: usize,
    on_jump_input: impl Fn(String) -> M + 'a,
    on_jump_submit: impl Fn(String) -> M + 'a,
) -> cosmic::Element<'a, M> {
    let value = app.jump_field_text();
    let row = Row::new()
        .spacing(jump_suffix_spacing())
        .push(cosmic::Element::from(
            TextInput::new(JUMP_PLACEHOLDER, &value)
                // The theme carries the interface font (task 101); the
                // field's text styles from it.
                .font(cosmic::font::default())
                .id(jump_field_id())
                .width(JUMP_INPUT_WIDTH)
                .on_input(on_jump_input)
                .on_submit(on_jump_submit(value)),
        ))
        // The bare `Text`'s ink rides the baseline (its line box carries
        // empty descender space below), so it sits a few px above the
        // `TextInput`'s re-centered digits (task 106); the top padding
        // drops the suffix's ink onto the input's midline (measured,
        // task 111).
        .push(
            Container::new(text(format!(" / {total}")).font(cosmic::font::default()))
                .padding(cosmic::iced::padding::top(JUMP_SUFFIX_TOP_NUDGE)),
        );
    row.into()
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
/// The header View menu's trigger label (task 134): the "View" text
/// label — the zoom rows' home, moved out of the File menu. Styled by
/// the cosmic menu's root button like the File trigger (task 102).
pub const VIEW_MENU_LABEL: &str = "View";
/// The header Help menu's trigger label (task 153): the "Help" text
/// label — the About row's home, a third root beside File and View.
/// Styled by the cosmic menu's root button like the other two
/// triggers (task 102).
pub const HELP_MENU_LABEL: &str = "Help";
/// The "New window" entry's text (task 137) — the File menu's second
/// row, behind "Open file…" (task 144). No ellipsis: the action
/// completes immediately (unlike "Open file…", which opens a
/// picker).
pub const NEW_WINDOW_TEXT: &str = "New window";
/// The "Open file…" entry's text (task 065).
pub const OPEN_FILE_TEXT: &str = "Open file…";
/// The "Document properties…" entry's text (task 066).
pub const PROPERTIES_TEXT: &str = "Document properties…";
/// The chat panel's menu row (task 159).
pub const CHAT_PANEL_TEXT: &str = "Chat panel";
/// The "Quote selection" row (task 173): quotes the current selection
/// into the chat panel's draft — behind the chat row, disabled while
/// no selection is open.
pub const QUOTE_SELECTION_TEXT: &str = "Quote selection";
/// The "About provoli…" entry's text (task 153), the Help menu's row.
/// The ellipsis: the action opens a panel — like "Open file…" and
/// "Document properties…", unlike the immediately-completing
/// "New window" (task 137).
pub const ABOUT_TEXT: &str = "About provoli…";
/// The zoom rows' text (task 099; the View menu, task 134): the main
/// pane's zoom controls, in the menu as flat rows.
pub const ZOOM_IN_TEXT: &str = "Zoom in";
pub const ZOOM_OUT_TEXT: &str = "Zoom out";
pub const ZOOM_RESET_TEXT: &str = "Reset zoom to 100%";
/// The recents folder's row text (task 093).
pub const RECENTS_TEXT: &str = "Recents";
/// The header menus' uniform dropdown width (task 134's
/// `ItemWidth::Uniform`; widened for the rows' key columns, task
/// 135): wide enough for the widest rows — the View menu's
/// "Reset zoom to 100%" with its "Ctrl + 0" key and the File menu's
/// "New window" with its "Ctrl + Shift + N" key (task 137; the two
/// totals are near-equal, the keys measured against the system
/// font) — and the long recent file names the File menu's rows
/// middle-ellipsize within.
pub const FILE_MENU_WIDTH: u16 = 224;
/// The search's magnifier (task 102): the COSMIC symbolic XDG icon —
/// the platform's real search icon, resolved against the system's icon
/// theme and following its color (task 100's U+1F50D stand-in is gone:
/// the headless renderer drew it in a color no theme chose).
const SEARCH_ICON_NAME: &str = "system-search-symbolic";
/// The open field's magnifier's size (task 102).
const SEARCH_ICON_SIZE: u16 = 16;
/// The open field's magnifier's distance from the field's left edge
/// (task 106): the overlay's position, matching the field's former
/// `leading_icon`.
const SEARCH_ICON_X: f32 = 16.0;
/// The open field's left padding (task 106): reserves the space the
/// overlaid magnifier occupies, so the typed text begins to its right.
const SEARCH_TEXT_LEFT_PADDING: f32 = 48.0;
/// The header's search icon (task 102): the symbolic XDG icon named
/// `SEARCH_ICON_NAME` — the lookup follows the active icon theme, so
/// the icon's ink is the theme's, not ours.
fn search_icon() -> cosmic::widget::icon::Named {
    cosmic::widget::icon::from_name(SEARCH_ICON_NAME)
}
const SEARCH_FIELD_WIDTH: Length = Length::Fixed(200.0);
/// The open field's placeholder (task 106): drawn by the centered
/// stand-in overlay, not by the field itself (whose own placeholder is
/// empty — the platform widget would left-align it).
const SEARCH_PLACEHOLDER: &str = "Search…";
/// The search's match-case toggle's label (task 071): highlighted while
/// matching distinguishes case.
const CASE_TOGGLE_LABEL: &str = "Aa";
/// The jump-to-page input's width (task 060; task 111's split): just
/// wide enough for a 3-digit page (measured 24.0 px of digits at the
/// field's 14 px font, task 111) plus the field's padding — the static
/// `" / total"` suffix beside it sizes to its own digits.
const JUMP_INPUT_WIDTH: Length = Length::Fixed(40.0);
/// The gap between the jump input and its static `" / total"` suffix
/// (task 111; task 113): the theme's `space_xxxs` — the density's
/// smallest gap, as every other 4 px gap in the app (task 098's
/// density contract); the suffix's leading space adds a little more.
fn jump_suffix_spacing() -> f32 {
    cosmic::theme::spacing().space_xxxs as f32
}
/// The suffix's top padding (task 111; task 113): the bare `Text`'s
/// ink rides the baseline, so without it the `" / total"` sits ~5 px
/// above the `TextInput`'s re-centered digits (task 106). The value
/// is a direct measurement — at 5.0 px both ink centers land on the
/// box midline in the 2× headless composite (task 111) — not a
/// derivation from the padding geometry (the padded `Container`
/// re-centers under the `Row`'s center alignment), so do not
/// "correct" it to another number.
const JUMP_SUFFIX_TOP_NUDGE: f32 = 5.0;
/// The jump-to-page field's placeholder (task 082): guidance, not the
/// literal template of the mirror the input shows with a document open
/// (the current page, beside its static `" / total"` suffix — task 111).
/// It shows only while the user has cleared the input with a document
/// open — never in the no-document state, where the field itself is
/// absent (task 114).
const JUMP_PLACEHOLDER: &str = "Go to page…";

#[cfg(test)]
mod tests {
    use super::{file_name, jump_field_id, magnifier_button_id, search_field_id};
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

    #[test]
    fn magnifier_button_id_is_stable() {
        // The tests find the magnifier by this exact id: repeated calls
        // must return the same id.
        assert_eq!(magnifier_button_id(), magnifier_button_id());
    }
}
