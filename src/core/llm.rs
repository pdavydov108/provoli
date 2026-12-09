//! Talking to the LLM (task 157, M20): the seam the chat panel
//! (task 159) and the key store (task 158) build on.
//!
//! The client is provider-agnostic — any OpenAI-compatible endpoint
//! (Ollama, LM Studio, vLLM, OpenRouter, OpenAI itself) via the base
//! URL in [`Settings`]. A missing key is an empty string, which local
//! providers accept (they ignore the Authorization header), so local
//! models need no key at all.
//!
//! The send path lives behind the [`Backend`] trait: the app holds an
//! `Arc<dyn Backend>`, the real [`Live`] backend talks to the model,
//! and tests substitute canned replies — no test ever touches the
//! network. The wire types (`async_openai`) stay inside this module;
//! the UI sees only [`Message`], [`Request`], and [`LlmError`].

use std::future::Future;
use std::pin::Pin;

use secrecy::{ExposeSecret, SecretString};

use async_openai::Client;
use async_openai::config::OpenAIConfig;
use async_openai::error::OpenAIError;
use async_openai::types::chat::{
    ChatCompletionRequestMessage, CreateChatCompletionRequest, CreateChatCompletionResponse,
};

/// Who wrote a message: the two roles a chat session needs. The
/// system prompt is assembled inside [`wire_request`], never part of
/// the history the UI holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The user's turn.
    User,
    /// The model's reply, kept so the next request carries the
    /// conversation.
    Assistant,
}

/// One message of the session's history — the UI's turn with the
/// model. The history lives in the session only (task 159: no
/// persistence across sessions in M20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Who wrote it.
    pub role: Role,
    /// Its text.
    pub text: String,
}

/// What it takes to reach a model: where (the OpenAI-compatible base
/// URL), which model, and the API key. Task 158's key store resolves
/// the key — an env override, then the OS keyring — and fills this
/// in; an empty key is the local-provider case (Ollama, LM Studio
/// ignore the Authorization header), so it is never an error.
pub struct Settings {
    /// The endpoint's base URL, e.g. `http://localhost:11434/v1`
    /// (Ollama) or `https://api.openai.com/v1`.
    pub base_url: String,
    /// The model id to ask for, e.g. `llama3` or `gpt-4o`.
    pub model: String,
    /// The API key, in its zeroizing home (async-openai holds keys
    /// the same way); empty for local providers.
    pub api_key: SecretString,
}

/// One chat request: the history so far plus, when the user turned
/// the toggle on (task 159), the current page's extracted text — the
/// model then comments on what the user is looking at. Owned and
/// `'static`-friendly so the send path can run under `Task::perform`.
pub struct Request {
    /// The conversation so far, oldest first.
    pub history: Vec<Message>,
    /// The current page's extracted text, when the context toggle is
    /// on (task 159 snapshots it at send time).
    pub page_text: Option<String>,
}

/// Why a chat request failed — mapped to a message the UI can show.
#[derive(Debug)]
pub enum LlmError {
    /// The request failed on the wire: transport, API, or response
    /// (async-openai's own error, kept as the source).
    Wire(OpenAIError),
    /// The reply carried neither text nor a refusal — nothing to show.
    EmptyReply,
}

impl From<OpenAIError> for LlmError {
    fn from(inner: OpenAIError) -> Self {
        Self::Wire(inner)
    }
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wire(inner) => write!(f, "chat request failed: {inner}"),
            Self::EmptyReply => write!(f, "the model returned no text"),
        }
    }
}

impl std::error::Error for LlmError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Wire(inner) => Some(inner),
            Self::EmptyReply => None,
        }
    }
}

/// A boxed, owned future — the seam's return type. `Task::perform`
/// (the app's established async pattern) needs a `'static` future,
/// and the trait object erases the backend's concrete type.
type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// The send seam (task 157): one chat request in, the reply text
/// out. The app holds an `Arc<dyn Backend>` and runs `chat` under
/// `Task::perform`; the real [`Live`] backend talks to the model,
/// while tests — this module's and task 159's UI tests — substitute
/// canned replies, so no test ever touches the network.
pub trait Backend: Send + Sync {
    /// Send `request`, resolve to the reply's text.
    fn chat(&self, request: Request) -> BoxFuture<'_, Result<String, LlmError>>;
}

/// The real backend: one chat completion over the wire, through
/// async-openai. Provider-agnostic — the base URL in [`Settings`]
/// decides where requests go (any OpenAI-compatible endpoint:
/// Ollama, LM Studio, vLLM, OpenRouter, OpenAI itself).
pub struct Live {
    client: Client<OpenAIConfig>,
    model: String,
}

impl Live {
    /// Build the client from the settings. Building never touches
    /// the network; the key comes through [`Settings::api_key`]
    /// (task 158's store resolves it), never hard-coded.
    pub fn new(settings: &Settings) -> Self {
        Self {
            client: Client::with_config(config(settings)),
            model: settings.model.clone(),
        }
    }
}

impl Backend for Live {
    fn chat(&self, request: Request) -> BoxFuture<'_, Result<String, LlmError>> {
        Box::pin(async move {
            let wire = wire_request(&self.model, &request.history, request.page_text.as_deref());
            let response = self.client.chat().create(wire).await?;
            reply_text(&response)
        })
    }
}

/// The wire config for the settings: the base URL and the key
/// override async-openai's env-var defaults (`OPENAI_API_BASE`,
/// `OPENAI_API_KEY`), so the app's settings — not the environment —
/// decide where requests go. Both are always set, even when empty:
/// an empty key is the local-provider case, not a missing value.
fn config(settings: &Settings) -> OpenAIConfig {
    OpenAIConfig::new()
        .with_api_base(settings.base_url.as_str())
        .with_api_key(settings.api_key.expose_secret())
}

/// The system message that frames the conversation (task 157): the
/// assistant's persona, plus the current page's extracted text when
/// the user turned the context toggle on (task 159). The exact
/// wording lives here — one decision, tested without a network.
fn system_prompt(page_text: Option<&str>) -> String {
    const PERSONA: &str = "You are the assistant of provoli, a PDF viewer. \
        The user is reading a PDF document: answer their questions and, \
        when asked, comment on the document.";
    // A page whose text extracted blank (a scanned page) carries no
    // context — treat it as absent rather than appending nothing.
    let page_text = page_text.map(str::trim).filter(|text| !text.is_empty());
    match page_text {
        None => PERSONA.to_owned(),
        Some(text) => format!(
            "{PERSONA}\n\nThe user is currently looking at this page of the \
             PDF. Its extracted text follows:\n\n{text}"
        ),
    }
}

/// Build the wire request: the system message (persona + optional
/// page text) followed by the history, oldest first.
fn wire_request(
    model: &str,
    history: &[Message],
    page_text: Option<&str>,
) -> CreateChatCompletionRequest {
    let mut messages = vec![ChatCompletionRequestMessage::System(
        system_prompt(page_text).as_str().into(),
    )];
    messages.extend(history.iter().map(|message| match message.role {
        Role::User => ChatCompletionRequestMessage::User(message.text.as_str().into()),
        Role::Assistant => ChatCompletionRequestMessage::Assistant(message.text.as_str().into()),
    }));
    CreateChatCompletionRequest {
        messages,
        model: model.to_owned(),
        ..Default::default()
    }
}

/// The text, unless it is blank: a whitespace-only string is no
/// text (a provider quirk), so the caller falls back.
fn nonblank(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// The reply's text: the first choice's message — its content or,
/// when the model refused, its refusal (a blank content does not
/// mask a present refusal). Only a reply carrying neither is an
/// error (nothing to show).
fn reply_text(response: &CreateChatCompletionResponse) -> Result<String, LlmError> {
    let message = response
        .choices
        .first()
        .map(|choice| &choice.message)
        .ok_or(LlmError::EmptyReply)?;
    nonblank(message.content.as_deref())
        .or_else(|| nonblank(message.refusal.as_deref()))
        .map(str::to_owned)
        .ok_or(LlmError::EmptyReply)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures::executor::block_on;
    use secrecy::SecretString;

    use super::*;
    use async_openai::config::Config;
    use async_openai::types::chat::{
        ChatChoice, ChatCompletionRequestAssistantMessageContent,
        ChatCompletionRequestSystemMessageContent, ChatCompletionRequestUserMessageContent,
        ChatCompletionResponseMessage,
    };

    fn settings(base_url: &str, model: &str, api_key: &str) -> Settings {
        Settings {
            base_url: base_url.to_owned(),
            model: model.to_owned(),
            api_key: SecretString::from(api_key),
        }
    }

    #[test]
    fn config_carries_the_base_url_and_the_key() {
        let config = config(&settings("http://localhost:11434/v1", "llama3", "test-key"));
        assert_eq!(config.api_base(), "http://localhost:11434/v1");
        assert_eq!(config.api_key().expose_secret(), "test-key");
    }

    #[test]
    fn an_empty_key_builds_for_local_providers() {
        // The key comes through the settings seam, never hard-coded:
        // empty stays empty, and the client builds without a network.
        let local = settings("http://localhost:1234/v1", "local-model", "");
        let config = config(&local);
        assert_eq!(config.api_key().expose_secret(), "");
        let _live = Live::new(&local);
    }

    #[test]
    fn request_carries_the_history_and_the_page_text() {
        let history = vec![
            Message {
                role: Role::User,
                text: "hello".into(),
            },
            Message {
                role: Role::Assistant,
                text: "hi!".into(),
            },
            Message {
                role: Role::User,
                text: "comment on this".into(),
            },
        ];
        let request = wire_request("llama3", &history, Some("page text here"));
        assert_eq!(request.model, "llama3");
        // The system message first: the persona plus the page text.
        let ChatCompletionRequestMessage::System(system) = &request.messages[0] else {
            panic!("the first message is the system prompt");
        };
        let ChatCompletionRequestSystemMessageContent::Text(text) = &system.content else {
            panic!("the system message carries text");
        };
        assert!(text.contains("provoli"), "{text}");
        assert!(text.contains("page text here"), "{text}");
        // The history follows, role for role.
        assert_eq!(request.messages.len(), 4);
        let ChatCompletionRequestMessage::User(user) = &request.messages[1] else {
            panic!("message 1 is the user's");
        };
        let ChatCompletionRequestUserMessageContent::Text(text) = &user.content else {
            panic!("the user message carries text");
        };
        assert_eq!(text, "hello");
        let ChatCompletionRequestMessage::Assistant(assistant) = &request.messages[2] else {
            panic!("message 2 is the assistant's");
        };
        let Some(ChatCompletionRequestAssistantMessageContent::Text(text)) =
            assistant.content.as_ref()
        else {
            panic!("the assistant message carries text");
        };
        assert_eq!(text, "hi!");
        let ChatCompletionRequestMessage::User(last) = &request.messages[3] else {
            panic!("message 3 is the user's");
        };
        let ChatCompletionRequestUserMessageContent::Text(text) = &last.content else {
            panic!("the user message carries text");
        };
        assert_eq!(text, "comment on this");
    }

    #[test]
    fn request_without_page_text_carries_only_the_persona() {
        let history = vec![Message {
            role: Role::User,
            text: "hello".into(),
        }];
        let request = wire_request("llama3", &history, None);
        assert_eq!(request.messages.len(), 2);
        let ChatCompletionRequestMessage::System(system) = &request.messages[0] else {
            panic!("the first message is the system prompt");
        };
        let ChatCompletionRequestSystemMessageContent::Text(text) = &system.content else {
            panic!("the system message carries text");
        };
        assert!(text.contains("provoli"), "{text}");
        assert!(!text.contains("extracted text"), "{text}");
    }

    #[test]
    fn blank_page_text_is_treated_as_absent() {
        let request = wire_request("llama3", &[], Some("   \n "));
        let ChatCompletionRequestMessage::System(system) = &request.messages[0] else {
            panic!("the first message is the system prompt");
        };
        let ChatCompletionRequestSystemMessageContent::Text(text) = &system.content else {
            panic!("the system message carries text");
        };
        assert!(!text.contains("extracted text"), "{text}");
    }

    #[test]
    fn reply_text_extracts_the_first_choice() {
        let response = CreateChatCompletionResponse {
            choices: vec![ChatChoice {
                message: ChatCompletionResponseMessage {
                    content: Some("the reply".into()),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(reply_text(&response).unwrap(), "the reply");
    }

    #[test]
    fn reply_text_falls_back_to_the_refusal() {
        let response = CreateChatCompletionResponse {
            choices: vec![ChatChoice {
                message: ChatCompletionResponseMessage {
                    refusal: Some("I can't comment on that.".into()),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(reply_text(&response).unwrap(), "I can't comment on that.");
    }

    #[test]
    fn a_blank_content_does_not_mask_a_present_refusal() {
        // Review round 1's nit: `.or()` fell back only on `None`, so
        // a whitespace-only content masked a refusal.
        let response = CreateChatCompletionResponse {
            choices: vec![ChatChoice {
                message: ChatCompletionResponseMessage {
                    content: Some("  ".into()),
                    refusal: Some("I can't comment on that.".into()),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(reply_text(&response).unwrap(), "I can't comment on that.");
    }

    #[test]
    fn a_reply_without_text_is_an_error() {
        // No choices, and a choice whose message carries neither
        // content nor refusal: both are EmptyReply, never a panic.
        assert!(matches!(
            reply_text(&CreateChatCompletionResponse::default()),
            Err(LlmError::EmptyReply)
        ));
        let empty = CreateChatCompletionResponse {
            choices: vec![ChatChoice::default()],
            ..Default::default()
        };
        assert!(matches!(reply_text(&empty), Err(LlmError::EmptyReply)));
    }

    #[test]
    fn wire_errors_display_with_context() {
        let error: LlmError = OpenAIError::InvalidArgument("boom".into()).into();
        let text = error.to_string();
        assert!(text.contains("chat request failed"), "{text}");
        assert!(text.contains("boom"), "{text}");
        assert!(std::error::Error::source(&error).is_some());
        assert_eq!(
            LlmError::EmptyReply.to_string(),
            "the model returned no text"
        );
    }

    #[test]
    fn live_is_send_and_sync_for_the_seam() {
        // The `Backend` supertrait needs it; pinned here so task
        // 159's `Arc<dyn Backend>` coercion never surprises.
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Live>();
    }

    /// A canned backend: the seam's whole point — task 159's UI
    /// tests (and this one) substitute replies without a network.
    struct Canned(String);

    impl Backend for Canned {
        fn chat(&self, _request: Request) -> BoxFuture<'_, Result<String, LlmError>> {
            Box::pin(async move { Ok(self.0.clone()) })
        }
    }

    #[test]
    fn the_seam_answers_through_a_trait_object() {
        let backend: Arc<dyn Backend> = Arc::new(Canned("canned reply".into()));
        let request = Request {
            history: vec![Message {
                role: Role::User,
                text: "hello".into(),
            }],
            page_text: None,
        };
        // The future runs to completion off any executor — the app's
        // `Task::perform` drives it the same way in task 159.
        let reply = block_on(backend.chat(request));
        assert_eq!(reply.unwrap(), "canned reply");
    }
}
