//! The chat panel (task 159): ask the open document's LLM for
//! comments — the session's message history, an input field, send, and
//! the reply, plus the include-context toggle that attaches the page's
//! extracted text — the chapter under the scroll's for a book (task
//! 204), the label following — and the settings entry point (task 158's
//! dialog).
//!
//! Placement (the task's unsettled decision, kept local): a docked
//! right column over the panes — an overlay in iced's `Stack` sense:
//! the panel's own widgets capture their events, everything else falls
//! through to the document, so the user keeps reading while the model
//! answers. Moving the panel later (a pane, a window) is a change here
//! and in the `view` nesting, nothing else.
//!
//! The chrome — the title, the `×`, the dark floating container — is
//! the popups' shared one ([`super::properties::panel_chrome_body`]),
//! so the panel reads like the document-properties panel and the About
//! panel.

use cosmic::iced::keyboard::{Key, key::Named};
use cosmic::iced::theme::{Base, Palette};
use cosmic::iced::widget::markdown::{self, Settings, Style};
use cosmic::iced::widget::tooltip::Position;
use cosmic::iced::widget::{Checkbox, Column, Row, Scrollable, Space, button, text};
use cosmic::iced::{Background, Border, Color, Length, Pixels};
use cosmic::widget::text_editor::{Action, Binding, KeyPress, Status};
// The cosmic helper, not iced's bare constructor: it attaches the
// theme's `Container::Tooltip` class — the dark box behind the label
// (task 190).
use cosmic::widget::tooltip;

use super::properties::{panel_chrome_body, row_spacing};
use super::state::{ChatPanelState, Turn};
use crate::core::llm::Role;

/// The panel's title (task 159), as the popups' titles are theirs.
const PANEL_TITLE: &str = "Chat";
/// The close button's tooltip (task 159): mirrors the title.
const CLOSE_TOOLTIP: &str = "Close chat";
/// The settings button's glyph (task 159): the gear, as the menu bar's
/// glyphs are glyphs.
const SETTINGS_GLYPH: &str = "⚙";
/// The settings button's tooltip (task 159).
const SETTINGS_TOOLTIP: &str = "Chat settings…";
/// The user's turns' caption (task 159).
const USER_CAPTION: &str = "You";
/// The model's turns' caption (task 159).
const ASSISTANT_CAPTION: &str = "Assistant";
/// The in-flight line (task 159): shown while the seam's future is
/// unresolved, so a send never looks lost.
const PENDING_TEXT: &str = "waiting for the model…";
/// The error row's prefix (task 159): the seam's message follows.
const ERROR_PREFIX: &str = "Error: ";
/// The page-context toggle's label for a document (task 159).
const INCLUDE_PAGE_LABEL: &str = "include current page";
/// The same toggle's label while a book is open (task 204): a book's
/// pages are an emulation of pagination, so what the toggle attaches
/// is the chapter under the scroll — the label says so.
const INCLUDE_CHAPTER_LABEL: &str = "include current chapter";

/// The include-page toggle's label for the open file (task 204): the
/// chapter's for a book, the page's otherwise.
pub fn include_label(book_open: bool) -> &'static str {
    if book_open {
        INCLUDE_CHAPTER_LABEL
    } else {
        INCLUDE_PAGE_LABEL
    }
}
/// The input field's placeholder (task 159).
const INPUT_PLACEHOLDER: &str = "Ask about the document…";
/// The send button's text (task 159).
const SEND_TEXT: &str = "Send";
/// The markdown body text size (task 166): the app's base size — iced's
/// own markdown widget defaults to 16 px, design.md's Type section sets
/// the app's at 14. Headings scale from it automatically.
const MARKDOWN_TEXT_SIZE: Pixels = Pixels(14.0);
/// The editor's fixed height (task 175): five lines of the app's 14 px
/// text at the field's default 1.4 line height — 5 × 14 × 1.4 = 98 px
/// of text — plus the field's 5 px padding on each edge. A longer draft
/// scrolls inside the field; the field never grows (no auto-grow).
const EDITOR_HEIGHT: Pixels = Pixels(5.0 * 14.0 * 1.4 + 10.0);

/// The chat panel (task 159): `state`'s history, the multiline editor
/// (task 175), the toggle — labelled by [`include_label`] for the open
/// file (task 204) — and the pending/error rows, in the shared chrome,
/// right-docked over the panes. One closure per interactive
/// widget — the same shape [`super::chat_settings::popup`] carries.
/// `on_send` is `Copy`: the editor's key binding and the Send button
/// share it, and the binding (stored in the widget, `'a`) owns a copy.
/// `M` is `'static`: the vendored editor wrapper's builder requires it.
#[allow(
    clippy::too_many_arguments,
    reason = "the panel's state plus one closure per interactive widget"
)]
pub fn panel<'a, M: 'a + Clone + 'static>(
    state: &'a ChatPanelState,
    include_label: &'a str,
    on_action: impl Fn(Action) -> M + 'a,
    on_send: impl Fn() -> M + Copy + 'a,
    // `Clone`: the history clones it per row — each row's markdown
    // widget owns its link-click closure, so none of them borrows the
    // panel's frame (the other closures move into their one widget).
    on_link: impl Fn(String) -> M + Clone + 'a,
    on_include_page: impl Fn() -> M + 'a,
    on_settings: impl Fn() -> M + 'a,
    on_close: impl Fn() -> M + 'a,
) -> cosmic::Element<'a, M> {
    let mut body = Column::new().spacing(row_spacing());
    // The settings entry, right-aligned above the history.
    body = body.push(
        Row::new()
            .push(Space::new().width(Length::Fill))
            .push(tooltip(
                button(text(SETTINGS_GLYPH))
                    .on_press(on_settings())
                    .class(cosmic::theme::iced::Button::Secondary),
                text(SETTINGS_TOOLTIP),
                Position::Top,
            )),
    );
    // The history fills the panel's leftover height and scrolls; the
    // user's turns sit right, the model's left, so a glance tells the
    // conversation apart.
    body = body.push(Scrollable::new(history(state, on_link)).height(Length::Fill));
    if state.pending() {
        body = body.push(text(PENDING_TEXT));
    }
    if let Some(error) = state.error() {
        body = body.push(text(format!("{ERROR_PREFIX}{error}")));
    }
    body = body.push(
        Checkbox::new(state.include_page())
            .label(include_label)
            // `move`: the parameter is `'a`-bounded, and moving it in
            // keeps the closure `'a` too — a borrow would outlive the
            // function body.
            .on_toggle(move |_checked: bool| on_include_page()),
    );
    body = body.push(
        Row::new()
            .spacing(row_spacing())
            .push(
                // The multiline editor (task 175): the app owns the
                // content, the field renders it, and every edit
                // arrives as an action. The width defaults to fill;
                // the height is the fixed five lines. No id: the
                // wrapper's tree delegates `id()` to the inner editor,
                // so a named id lands on both trees and the runtime's
                // named-state cache mis-pairs them across frames (the
                // vendored wrapper's bug; task 175's Notes) — the
                // tests find the field by bounds instead.
                cosmic::widget::TextEditor::new(state.content())
                    .placeholder(INPUT_PLACEHOLDER)
                    .style(editor_style)
                    .on_action(on_action)
                    .key_binding(move |key_press| editor_key_binding(key_press, on_send))
                    .height(EDITOR_HEIGHT),
            )
            .push(
                button(text(SEND_TEXT))
                    // Disabled while a send is in flight (the state
                    // guard ignores the second send too — the button
                    // just says so).
                    .on_press_maybe((!state.pending()).then(on_send))
                    .class(cosmic::theme::iced::Button::Primary),
            ),
    );
    // The chrome, then the right dock: the spacer row pushes the panel
    // to the right edge at full height.
    let panel =
        panel_chrome_body(PANEL_TITLE, CLOSE_TOOLTIP, on_close(), body).height(Length::Fill);
    cosmic::Element::from(
        Row::new()
            .push(Space::new().width(Length::Fill))
            .push(panel),
    )
}

/// The editor's key binding (task 175): a bare Enter — focused, no
/// modifiers — sends: the custom binding carries the send message,
/// which the widget publishes straight to the app. Every other press
/// delegates to the default binding (`Binding::from_key_press`): a
/// custom binding *replaces* the catalog entirely, so the delegation
/// is what keeps Shift+Enter's newline, the clipboard bindings, and
/// the motions working. `None` — an unfocused press, or one the
/// default binding does not claim (the app's hotkeys, delivered as
/// control characters) — leaves the press unconsumed, so the app's
/// own key handling sees it (task 130's capture, task 173's quote).
fn editor_key_binding<M>(key_press: KeyPress, on_send: impl Fn() -> M) -> Option<Binding<M>> {
    if matches!(key_press.status, Status::Focused { .. })
        && key_press.key == Key::Named(Named::Enter)
        && key_press.modifiers.is_empty()
    {
        return Some(Binding::Custom(on_send()));
    }
    Binding::from_key_press(key_press)
}

/// The editor's field chrome (task 176): the theme styles the editor as
/// an opaque box — its text_editor Catalog arm fills with `bg_color` —
/// while the single-line field this replaced wore the theme's flat
/// field appearance: a 25%-alpha `small_widget` tint and a 1 px border
/// (the divider at rest, `on` when hovered, the accent when focused).
/// This override puts the flat look back, mirroring the theme's
/// text_input Catalog arm (the vendored `theme/style/iced.rs`); a
/// vendor patch is not the option (the recorded decision). The
/// value/placeholder/selection colours stay the theme editor's own —
/// identical to the text_input arm's.
fn editor_style(theme: &cosmic::Theme, status: Status) -> cosmic::widget::text_editor::Style {
    let cosmic = theme.cosmic();
    let container = theme.current_container();
    // The tint: the theme's small-widget colour at a quarter of its
    // alpha — iced's `Color` carries the alpha channel, so the quarter
    // is a struct update (our Cargo.toml has no `palette` dependency,
    // and `WithAlpha` lives there).
    let tint = Color {
        a: 0.25,
        ..Color::from(container.small_widget)
    };
    let border_colour = match status {
        Status::Active | Status::Disabled => Color::from(container.component.divider),
        Status::Hovered => Color::from(container.on),
        Status::Focused { .. } => Color::from(cosmic.accent.base),
    };
    cosmic::widget::text_editor::Style {
        background: Background::Color(tint),
        border: Border {
            radius: cosmic.corner_radii.radius_s.into(),
            width: 1.0,
            color: border_colour,
        },
        placeholder: Color {
            a: 0.7,
            ..Color::from(cosmic.palette.neutral_9)
        },
        value: Color::from(cosmic.palette.neutral_9),
        selection: Color::from(cosmic.accent.base),
    }
}

/// The session's history, oldest first (task 159): one row per turn.
/// The assistant's turns render as markdown (task 166) — the reply
/// parsed once when it arrived rides in the turn, and iced's markdown
/// widget lays it out here.
fn history<'a, M: 'a + Clone>(
    state: &'a ChatPanelState,
    on_link: impl Fn(String) -> M + Clone + 'a,
) -> Column<'a, M, cosmic::Theme, cosmic::Renderer> {
    // The settings are computed once per history build, not per message
    // (task 166): the base text size is the app's 14 px, and the style
    // carries the active theme's palette — its primary is the link
    // color. The palette is iced's bridge off the cosmic theme (the
    // cosmic theme has no `From` into iced's own): the active theme's
    // is always defined, so the dark palette is a fallback the view
    // never actually takes.
    let style = cosmic::theme::active()
        .palette()
        .map(Style::from)
        .unwrap_or_else(|| Style::from(Palette::DARK));
    let settings = Settings::with_text_size(MARKDOWN_TEXT_SIZE, style);
    let mut column = Column::new().spacing(row_spacing());
    for turn in state.history() {
        // A clone per row: each row's markdown widget owns its
        // link-click closure, so nothing borrows this frame.
        column = column.push(message_row(turn, settings, on_link.clone()));
    }
    column
}

/// One turn of the history (task 159): the role's caption over the
/// text; the user's turns sit right, the model's left. The model's
/// turns render as markdown (task 166) — a link click reports the
/// URL through `on_link`; the reader's own turns stay plain text,
/// since parsing what they typed would mangle it.
fn message_row<'a, M: 'a + Clone>(
    turn: &'a Turn,
    settings: Settings,
    on_link: impl Fn(String) -> M + 'a,
) -> cosmic::Element<'a, M> {
    let caption = match turn.role {
        Role::User => USER_CAPTION,
        Role::Assistant => ASSISTANT_CAPTION,
    };
    let body: cosmic::Element<'a, M> = match &turn.markdown {
        // The reply parsed when it arrived: its items through iced's
        // markdown widget, the widget's link messages (`Uri`s) mapped
        // to the app's link-click message — `on_link` moves in, so the
        // element borrows nothing from this frame.
        Some(content) => markdown::view(content.items(), settings).map(on_link),
        // The reader's own turn: plain text, as typed.
        None => text(turn.text.as_str()).into(),
    };
    let column = Column::new()
        .spacing(row_spacing())
        .push(text(caption))
        .push(body);
    match turn.role {
        Role::User => cosmic::Element::from(
            Row::new()
                .push(Space::new().width(Length::Fill))
                .push(column),
        ),
        Role::Assistant => cosmic::Element::from(column),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Message;
    use cosmic::iced::core::SmolStr;
    use cosmic::iced::keyboard::{Modifiers, key::NativeCode};

    /// A key press in the shape the widget reports it: `key` and
    /// `modified_key` alike (the harness's press shape — the physical
    /// key unidentified), `status` as given.
    fn press(key: Key, modifiers: Modifiers, text: Option<&str>, status: Status) -> KeyPress {
        KeyPress {
            key: key.clone(),
            modified_key: key,
            physical_key: cosmic::iced::keyboard::key::Physical::Unidentified(
                NativeCode::Unidentified,
            ),
            modifiers,
            text: text.map(SmolStr::new_inline),
            status,
        }
    }

    fn focused_enter(modifiers: Modifiers) -> KeyPress {
        press(
            Key::Named(Named::Enter),
            modifiers,
            None,
            Status::Focused { is_hovered: false },
        )
    }

    /// Task 175's core: a bare Enter — focused, no modifiers — is the
    /// send: the binding carries the send message for the widget to
    /// publish.
    #[test]
    fn bare_enter_sends() {
        let binding = editor_key_binding(focused_enter(Modifiers::empty()), || Message::ChatSend);
        assert!(
            matches!(binding, Some(Binding::Custom(Message::ChatSend))),
            "a bare Enter carries the send message"
        );
    }

    /// Shift+Enter is the newline: the press delegates to the default
    /// binding, whose Enter arm breaks the line (the `modified_key`
    /// arm matches before any text branch).
    #[test]
    fn shift_enter_delegates_to_the_newline_binding() {
        let binding = editor_key_binding(focused_enter(Modifiers::SHIFT), || Message::ChatSend);
        assert!(
            matches!(binding, Some(Binding::Enter)),
            "Shift+Enter delegates to the default binding's newline"
        );
    }

    /// An unfocused field claims no Enter: the press stays for the
    /// app's own handling (the default binding's status guard).
    #[test]
    fn an_unfocused_enter_is_left_to_the_app() {
        let binding = editor_key_binding(
            press(
                Key::Named(Named::Enter),
                Modifiers::empty(),
                None,
                Status::Active,
            ),
            || Message::ChatSend,
        );
        assert!(binding.is_none(), "an unfocused field claims no Enter");
    }

    /// Task 173's pin survives the swap: Ctrl+Shift+Q — delivered as
    /// the control character `\u{11}` — is not the editor's; the press
    /// stays unconsumed so the app's quote hotkey fires.
    #[test]
    fn the_quote_hotkey_passes_through() {
        let binding = editor_key_binding(
            press(
                Key::Character(SmolStr::new_inline("q")),
                Modifiers::CTRL | Modifiers::SHIFT,
                Some("\u{11}"),
                Status::Focused { is_hovered: false },
            ),
            || Message::ChatSend,
        );
        assert!(binding.is_none(), "the hotkey passes the focused field by");
    }

    /// A plain letter types: the default binding's text branch inserts
    /// it.
    #[test]
    fn a_plain_letter_types() {
        let binding = editor_key_binding(
            press(
                Key::Character(SmolStr::new_inline("x")),
                Modifiers::empty(),
                Some("x"),
                Status::Focused { is_hovered: false },
            ),
            || Message::ChatSend,
        );
        assert!(
            matches!(binding, Some(Binding::Insert('x'))),
            "the letter inserts through the default binding"
        );
    }

    /// Ctrl+V is the clipboard paste (task 175's preservation): the
    /// default binding's combination arm claims it, so a pasted
    /// multiline draft arrives as one `Edit::Paste` the content
    /// inserts whole.
    #[test]
    fn ctrl_v_pastes() {
        let binding = editor_key_binding(
            press(
                Key::Character(SmolStr::new_inline("v")),
                Modifiers::CTRL,
                None,
                Status::Focused { is_hovered: false },
            ),
            || Message::ChatSend,
        );
        assert!(
            matches!(binding, Some(Binding::Paste)),
            "Ctrl+V is the clipboard paste"
        );
    }

    /// The field chrome (task 176): the flat tint the old `TextInput`
    /// wore — a quarter-alpha wash, never an opaque fill — and the 1 px
    /// border with its per-status colour (divider at rest, `on` hovered,
    /// accent focused).
    #[test]
    fn the_field_chrome_is_the_flat_tint() {
        let theme = cosmic::theme::active();
        let container = theme.current_container();
        let tint = Color {
            a: 0.25,
            ..Color::from(container.small_widget)
        };
        for status in [Status::Active, Status::Hovered, Status::Disabled] {
            let style = editor_style(&theme, status);
            assert_eq!(
                style.background,
                Background::Color(tint),
                "the tint is a quarter-alpha wash, not an opaque fill"
            );
            assert_eq!(style.border.width, 1.0, "the border stays 1 px");
        }
        assert_eq!(
            editor_style(&theme, Status::Active).border.color,
            Color::from(container.component.divider),
            "the resting border is the divider"
        );
        assert_eq!(
            editor_style(&theme, Status::Hovered).border.color,
            Color::from(container.on),
            "the hovered border is the container's on colour"
        );
        let focused = editor_style(&theme, Status::Focused { is_hovered: false });
        assert_eq!(
            focused.background,
            Background::Color(tint),
            "the focused field keeps the flat tint"
        );
        assert_eq!(
            focused.border.color,
            Color::from(theme.cosmic().accent.base),
            "the focused border is the accent"
        );
    }
}
