//! The chat settings dialog (task 158): the base URL, the model, and
//! the API key's state — the dialog the chat panel's entry point
//! (task 159 hangs off it) opens.
//!
//! The same iced overlay as the document-properties and About popups
//! (`super::properties`, `super::about`): while it is open, its
//! full-viewport backdrop catches every press and reports the close.
//! The chrome — the title, the `×`, the container — is shared too, so
//! the three popups read alike.
//!
//! The key field is masked (`text_input::secure`) and blank-on-save
//! keeps the stored key; when the keyring is unavailable the key
//! fields disable and the dialog says so — local models need no key
//! at all (task 158's graceful state).

use cosmic::Element;
use cosmic::iced::Length;
use cosmic::iced::widget::{Column, Container, Row, Space, TextInput, button, text};

use super::properties::{
    LABEL_SIZE, LABEL_WIDTH, Popup, panel_chrome_body, popup_backdrop, row_spacing,
};
use super::state::ChatState;

/// The chat settings popup: `content` wrapped so that, while
/// `state`'s dialog is open, the settings panel is shown above it
/// (task 158). The same overlay mechanism and close paths as the
/// document-properties popup ([`super::properties::popup`]): every
/// press while the panel is open — outside the panel, on the panel
/// itself — reports `on_close`.
// The view's callbacks, one per interactive widget — the same shape
// `panes_row` carries (task 150's note).
#[allow(
    clippy::too_many_arguments,
    reason = "the dialog's state plus one closure per interactive widget"
)]
pub fn popup<'a, M: 'a + Clone>(
    content: cosmic::Element<'a, M>,
    state: &'a ChatState,
    on_base_url: impl Fn(String) -> M + 'a,
    on_model: impl Fn(String) -> M + 'a,
    on_key: impl Fn(String) -> M + 'a,
    on_save: impl Fn() -> M + 'a,
    on_forget_key: impl Fn() -> M + 'a,
    on_close: impl Fn() -> M + 'a,
) -> cosmic::Element<'a, M> {
    let panel = state.open().then(|| {
        // One close message for both close paths, as the properties
        // popup builds them (task 082): the `×`'s and the backdrop's.
        popup_backdrop(
            panel(
                state,
                on_base_url,
                on_model,
                on_key,
                on_save,
                on_forget_key,
                on_close(),
            ),
            on_close,
        )
    });
    let children = match panel {
        Some(panel) => vec![content, panel],
        None => vec![content],
    };
    Element::new(Popup::new(children))
}

/// The panel itself: the base URL and the model as editable fields,
/// the key as a masked field with its status, and the actions — the
/// chrome shared with the other two popups (task 158).
fn panel<'a, M: 'a + Clone>(
    state: &'a ChatState,
    on_base_url: impl Fn(String) -> M + 'a,
    on_model: impl Fn(String) -> M + 'a,
    on_key: impl Fn(String) -> M + 'a,
    on_save: impl Fn() -> M + 'a,
    on_forget_key: impl Fn() -> M + 'a,
    close: M,
) -> Container<'a, M, cosmic::Theme, cosmic::Renderer> {
    let base_url = TextInput::new(DEFAULT_BASE_URL_PLACEHOLDER, state.base_url_draft())
        .width(Length::Fill)
        .on_input(on_base_url);
    let model = TextInput::new(DEFAULT_MODEL_PLACEHOLDER, state.model_draft())
        .width(Length::Fill)
        .on_input(on_model);
    // The key field: masked, and blank-on-save keeps the stored key.
    // Without a keyring there is nothing to read or write, so the
    // field disables — the vendored fork's TextInput reports
    // `Status::Disabled` without an `on_input`.
    let key = {
        let field = TextInput::new(KEY_PLACEHOLDER, state.key_draft())
            .secure(true)
            .width(Length::Fill);
        if state.keyring_available() {
            field.on_input(on_key)
        } else {
            field
        }
    };
    let mut body = Column::new().spacing(row_spacing());
    body = body
        .push(field_row("Base URL", base_url))
        .push(field_row("Model", model))
        .push(field_row("API key", key))
        .push(text(key_status(
            state.keyring_available(),
            state.key_stored(),
        )));
    // The actions, right-aligned: Save always; Forget key while a key
    // is stored and the keyring reachable. Save is the confirming
    // action (the accent); Forget is destructive but secondary — it
    // removes a convenience, not data (task 086's one-accent rule).
    let mut actions = Row::new().push(Space::new().width(Length::Fill));
    actions = actions.push(
        button(text(SAVE_TEXT))
            .on_press(on_save())
            .class(cosmic::theme::iced::Button::Primary),
    );
    if state.keyring_available() && state.key_stored() {
        actions = actions.push(
            button(text(FORGET_TEXT))
                .on_press(on_forget_key())
                .class(cosmic::theme::iced::Button::Secondary),
        );
    }
    body = body.push(actions);
    panel_chrome_body(PANEL_TITLE, CLOSE_TOOLTIP, close, body)
}

/// One field row: the label in the panels' shared label column, the
/// control beside it.
fn field_row<'a, M: 'a + Clone>(
    label: &'a str,
    control: impl Into<cosmic::Element<'a, M>>,
) -> Row<'a, M, cosmic::Theme, cosmic::Renderer> {
    Row::new()
        .push(
            text(label)
                .size(LABEL_SIZE)
                .width(Length::Fixed(LABEL_WIDTH)),
        )
        .push(control)
        .spacing(row_spacing())
}

/// The key's status line (task 158): the keyring's reach and whether
/// a key is stored — the dialog says so, and the unavailable state
/// names the fallback (local models need no key). Pure: the tests
/// drive it with synthetic facts.
fn key_status(available: bool, stored: bool) -> &'static str {
    if !available {
        KEY_STATUS_UNAVAILABLE
    } else if stored {
        KEY_STATUS_STORED
    } else {
        KEY_STATUS_NONE
    }
}

/// The panel's title (task 158): the dialog's name, as the other two
/// panels' titles are theirs.
const PANEL_TITLE: &str = "Chat settings";
/// The close button's tooltip (task 158): mirrors the title, as the
/// other panels'.
const CLOSE_TOOLTIP: &str = "Close chat settings";
/// The base URL field's placeholder: the default endpoint (task 158),
/// shown when the field is cleared.
const DEFAULT_BASE_URL_PLACEHOLDER: &str = crate::core::chat::DEFAULT_BASE_URL;
/// The model field's placeholder: the default model (task 158).
const DEFAULT_MODEL_PLACEHOLDER: &str = crate::core::chat::DEFAULT_MODEL;
/// The key field's placeholder (task 158): blank keeps the stored
/// key — the field never pre-fills it (the key stays in its zeroizing
/// home, `core::secrets`).
const KEY_PLACEHOLDER: &str = "leave blank to keep the stored key";
/// The Save button's text (task 158).
const SAVE_TEXT: &str = "Save";
/// The Forget key button's text (task 158).
const FORGET_TEXT: &str = "Forget key";
/// The status line while a key is stored (task 158). Read by the
/// app's dialog tests.
pub(crate) const KEY_STATUS_STORED: &str = "a key is stored";
/// The status line while no key is stored (task 158).
pub(crate) const KEY_STATUS_NONE: &str = "no key stored";
/// The status line while the keyring is unreachable (task 158): the
/// graceful state — the dialog says so and names the fallback. Read
/// by the app's dialog tests.
pub(crate) const KEY_STATUS_UNAVAILABLE: &str = "keyring unavailable — local models still work";

#[cfg(test)]
mod tests {
    use super::{KEY_STATUS_NONE, KEY_STATUS_STORED, KEY_STATUS_UNAVAILABLE, key_status};

    /// The status line covers the three facts (task 158): the
    /// keyring's reach and the stored key's presence.
    #[test]
    fn the_status_line_reports_the_key_facts() {
        assert_eq!(key_status(true, true), KEY_STATUS_STORED);
        assert_eq!(key_status(true, false), KEY_STATUS_NONE);
        // Unavailable wins over the stored fact: with no keyring the
        // stored key is unknown, and the dialog says so.
        assert_eq!(key_status(false, true), KEY_STATUS_UNAVAILABLE);
        assert_eq!(key_status(false, false), KEY_STATUS_UNAVAILABLE);
    }
}
