//! The chat's settings (task 158, M20): where to ask — the
//! OpenAI-compatible base URL — and which model, persisted as yaml on
//! the shared store mechanics (task 149), like the app's other stores.
//!
//! The API key is never here: `core::secrets` keeps it in the OS
//! keyring, and a test pins the yaml's absence of it. The shape feeds
//! `core::llm::Settings` at send time (task 159): the base URL and the
//! model from here, the key resolved from the key store.

use std::path::{Path, PathBuf};

use super::store;

/// The default settings file: `$HOME/.config/provoli/chat.yaml`. With
/// `HOME` unset (never, on a Linux desktop) the path is CWD-relative.
pub fn default_file() -> PathBuf {
    store::default_file("chat.yaml")
}

/// The default base URL: Ollama's local endpoint — the most common
/// local provider on Linux, and one that needs no API key.
pub const DEFAULT_BASE_URL: &str = "http://localhost:11434/v1";
/// The default model: Ollama's default chat model, the pair with
/// [`DEFAULT_BASE_URL`].
pub const DEFAULT_MODEL: &str = "llama3";

/// The chat's settings: the endpoint's base URL and the model id. No
/// API key — the key lives in the OS keyring (`core::secrets`), never
/// in a store file. Plain data: the dialog edits drafts and `save`
/// commits them.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Settings {
    /// The endpoint's base URL, e.g. `http://localhost:11434/v1`
    /// (Ollama) or `https://api.openai.com/v1`.
    pub base_url: String,
    /// The model id to ask for, e.g. `llama3` or `gpt-4o`.
    pub model: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_owned(),
            model: DEFAULT_MODEL.to_owned(),
        }
    }
}

/// The settings in `file`, or the default when it holds none: the
/// store's read policy (task 149) — a missing file is silent, an
/// unreadable or corrupt file is logged and loads the default.
pub fn load(file: &Path) -> Settings {
    store::read_yaml(file, "chat")
}

/// Write `settings` to `file`, creating the parent directory if
/// needed: the store's write policy (task 149). The API key is never
/// written — the shape has no field for it.
pub fn save(file: &Path, settings: &Settings) {
    store::write_yaml(file, "chat", settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store file in the system temp dir, unique to `test`, never
    /// the real `$HOME` — removed first (a leftover from a crashed
    /// run) and after the test (the `store.rs` pattern).
    fn temp_file(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("provoli-chat-{test}-{}.yaml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn finish(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    fn settings(base_url: &str, model: &str) -> Settings {
        Settings {
            base_url: base_url.to_owned(),
            model: model.to_owned(),
        }
    }

    #[test]
    fn settings_round_trip_through_write_and_read() {
        let path = temp_file("round-trip");
        let written = settings("https://api.openai.com/v1", "gpt-4o");
        save(&path, &written);
        assert_eq!(load(&path), written);
        finish(&path);
    }

    #[test]
    fn missing_and_corrupt_files_load_the_default() {
        // Missing: the default, silently.
        let path = temp_file("missing");
        assert_eq!(load(&path), Settings::default());
        // Corrupt: logged, the default all the same.
        std::fs::write(&path, b"not: [a valid settings file").expect("corrupt file writes");
        assert_eq!(load(&path), Settings::default());
        finish(&path);
    }

    #[test]
    fn the_default_is_the_ollama_pair() {
        // The out-of-box pair: a local endpoint that needs no key,
        // its provider's default model.
        let default = Settings::default();
        assert_eq!(default.base_url, DEFAULT_BASE_URL);
        assert_eq!(default.model, DEFAULT_MODEL);
        assert!(
            DEFAULT_BASE_URL.starts_with("http://localhost:"),
            "{DEFAULT_BASE_URL}"
        );
    }

    #[test]
    fn chat_default_file() {
        // The sibling stores' pattern (recents, state, user
        // bookmarks): the default lives under `$HOME`'s config dir.
        let default = default_file();
        assert!(
            default.ends_with(".config/provoli/chat.yaml"),
            "default is under $HOME: {default:?}"
        );
    }
}
