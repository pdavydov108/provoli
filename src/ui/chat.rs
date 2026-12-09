//! The chat panel (task 159): ask the open document's LLM for
//! comments — the session's message history, an input field, send, and
//! the reply, plus the "include current page" toggle that attaches the
//! page's extracted text and the settings entry point (task 158's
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

use cosmic::iced::Length;
use cosmic::iced::widget::tooltip::Position;
use cosmic::iced::widget::{
    Checkbox, Column, Row, Scrollable, Space, TextInput, button, text, tooltip,
};

use super::properties::{panel_chrome_body, row_spacing};
use super::state::ChatPanelState;
use crate::core::llm::{Message, Role};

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
/// The page-context toggle's label (task 159).
const INCLUDE_PAGE_LABEL: &str = "include current page";
/// The input field's placeholder (task 159).
const INPUT_PLACEHOLDER: &str = "Ask about the document…";
/// The send button's text (task 159).
const SEND_TEXT: &str = "Send";

/// The chat panel (task 159): `state`'s history, input, toggle, and
/// the pending/error rows, in the shared chrome, right-docked over the
/// panes. One closure per interactive widget — the same shape
/// [`super::chat_settings::popup`] carries.
#[allow(
    clippy::too_many_arguments,
    reason = "the panel's state plus one closure per interactive widget"
)]
pub fn panel<'a, M: 'a + Clone>(
    state: &'a ChatPanelState,
    on_input: impl Fn(String) -> M + 'a,
    on_send: impl Fn() -> M + 'a,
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
    body = body.push(Scrollable::new(history(state)).height(Length::Fill));
    if state.pending() {
        body = body.push(text(PENDING_TEXT));
    }
    if let Some(error) = state.error() {
        body = body.push(text(format!("{ERROR_PREFIX}{error}")));
    }
    body = body.push(
        Checkbox::new(state.include_page())
            .label(INCLUDE_PAGE_LABEL)
            // `move`: the parameter is `'a`-bounded, and moving it in
            // keeps the closure `'a` too — a borrow would outlive the
            // function body.
            .on_toggle(move |_checked: bool| on_include_page()),
    );
    body = body.push(
        Row::new()
            .spacing(row_spacing())
            .push(
                TextInput::new(INPUT_PLACEHOLDER, state.input())
                    .width(Length::Fill)
                    .on_input(on_input)
                    .on_submit(on_send()),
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

/// The session's history, oldest first (task 159): one row per message.
fn history<'a, M: 'a + Clone>(
    state: &'a ChatPanelState,
) -> Column<'a, M, cosmic::Theme, cosmic::Renderer> {
    let mut column = Column::new().spacing(row_spacing());
    for message in state.history() {
        column = column.push(message_row(message));
    }
    column
}

/// One message of the history (task 159): the role's caption over the
/// text; the user's turns sit right, the model's left.
fn message_row<'a, M: 'a + Clone>(message: &'a Message) -> cosmic::Element<'a, M> {
    let caption = match message.role {
        Role::User => USER_CAPTION,
        Role::Assistant => ASSISTANT_CAPTION,
    };
    let column = Column::new()
        .spacing(row_spacing())
        .push(text(caption))
        .push(text(message.text.as_str()));
    match message.role {
        Role::User => cosmic::Element::from(
            Row::new()
                .push(Space::new().width(Length::Fill))
                .push(column),
        ),
        Role::Assistant => cosmic::Element::from(column),
    }
}
