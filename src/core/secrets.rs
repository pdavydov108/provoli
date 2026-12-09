//! The API key's store (task 158, M20): the OS keyring behind a trait
//! seam, plus the resolution order the chat follows — a
//! `OPENAI_API_KEY` env override first (dev/CI only), then the
//! keyring, then "no key" (local providers accept an empty key).
//!
//! The keyring types stay inside this module (task 157's principle):
//! the seam sees [`KeyStoreError`], and the key crosses it as a plain
//! `String`/`&str` — the chat's send path wraps the resolved key in a
//! `secrecy::SecretString` (zeroized on drop, never Debug-printed),
//! and the key is never written to a store file (a test pins the
//! absence). A machine without a Secret Service provider degrades
//! gracefully: the key fields disable in the dialog (task 158), local
//! models need no key.

#[cfg(test)]
use std::sync::Mutex;

use secrecy::SecretString;

/// The keyring service under which provoli's key lives.
const KEYRING_SERVICE: &str = "provoli";
/// The keyring user: the app's one key entry — one key, not profiles
/// (task 158's out-of-scope).
const KEYRING_USER: &str = "api-key";
/// The env override's name (task 158): read ahead of the keyring, a
/// dev/CI convenience only — env setup for GUI apps is awkward for
/// end users, so the keyring is the only user-facing store.
const ENV_VAR: &str = "OPENAI_API_KEY";

/// The seam over the OS keyring (task 158): provoli's one key entry —
/// read, write, remove — plus an availability probe. The app holds an
/// `Arc<dyn KeyStore>`; the real [`KeyringStore`] talks to the
/// platform, tests substitute `FakeKeyStore` (test-gated) — no
/// headless test ever touches D-Bus.
pub trait KeyStore: Send + Sync {
    /// Whether the platform keyring is reachable at all. `false`
    /// degrades the dialog to local models (the key fields disable);
    /// the chat itself still runs — [`resolve`] falls back to no key.
    fn available(&self) -> bool;
    /// The stored key, or `None` when none is stored.
    fn get(&self) -> Result<Option<String>, KeyStoreError>;
    /// Store `key`, replacing any stored one.
    fn set(&self, key: &str) -> Result<(), KeyStoreError>;
    /// Remove the stored key. Removing none is not an error.
    fn delete(&self) -> Result<(), KeyStoreError>;
}

/// Why a key store operation failed: the platform's own error, kept
/// as the source (the repo's error convention — manual Display, no
/// thiserror; task 157's precedent).
pub struct KeyStoreError {
    inner: Box<dyn std::error::Error + Send + Sync>,
}

impl KeyStoreError {
    /// Wrap a store's error. Only this module's implementations build
    /// one — the seam's consumers read it, they never construct it.
    pub(crate) fn new(error: impl std::error::Error + Send + Sync + 'static) -> Self {
        Self {
            inner: Box::new(error),
        }
    }
}

impl std::fmt::Debug for KeyStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The inner error is not Debug; its message stands in.
        f.debug_struct("KeyStoreError")
            .field("message", &self.inner.to_string())
            .finish()
    }
}

impl std::fmt::Display for KeyStoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "key store: {}", self.inner)
    }
}

impl std::error::Error for KeyStoreError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.inner.as_ref())
    }
}

/// The real store: the platform keyring through the `keyring` crate's
/// v1 API — Secret Service over zbus on Linux, pure-Rust crypto, no C
/// build step (logged in `memory/decisions.md`). Constructing touches
/// nothing: the platform store initializes once per process, on first
/// entry use, and [`KeyringStore::available`] reports whether that
/// succeeded.
pub struct KeyringStore;

impl KeyringStore {
    /// The platform keyring store. Cheap and side-effect free: the
    /// platform store initializes lazily, on first use.
    pub fn new() -> Self {
        Self
    }
}

impl Default for KeyringStore {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyStore for KeyringStore {
    fn available(&self) -> bool {
        // `Entry::new` fails with `NoDefaultStore` when the one-time
        // platform-store initialization failed (`store_status` keeps
        // the real error); after the first call this is a LazyLock
        // read.
        entry().is_ok()
    }

    fn get(&self) -> Result<Option<String>, KeyStoreError> {
        match entry()?.get_password() {
            Ok(password) => Ok(Some(password)),
            // Nothing stored: not an error — "no key" is a state.
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(KeyStoreError::new(e)),
        }
    }

    fn set(&self, key: &str) -> Result<(), KeyStoreError> {
        entry()?.set_password(key).map_err(KeyStoreError::new)
    }

    fn delete(&self) -> Result<(), KeyStoreError> {
        // Removing none is not an error: the store ends keyless
        // either way.
        match entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(KeyStoreError::new(e)),
        }
    }
}

/// The process's keyring entry for provoli's key.
fn entry() -> Result<keyring::v1::Entry, KeyStoreError> {
    keyring::v1::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(KeyStoreError::new)
}

/// The key the chat asks with, resolved in order (task 158): the
/// `OPENAI_API_KEY` env override first — dev/CI only, see [`ENV_VAR`]
/// — then the store, then no key.
///
/// A store that is unavailable or refuses degrades to no key (logged):
/// local providers accept an empty key, so the chat still runs.
pub fn resolve(store: &dyn KeyStore) -> SecretString {
    resolve_with(store, std::env::var(ENV_VAR).ok())
}

/// [`resolve`] with the env read factored out, so tests drive every
/// branch without touching the process environment. A blank env value
/// counts as unset.
pub fn resolve_with(store: &dyn KeyStore, env: Option<String>) -> SecretString {
    if let Some(key) = env
        .map(|key| key.trim().to_owned())
        .filter(|key| !key.is_empty())
    {
        return SecretString::from(key);
    }
    match store.get() {
        Ok(Some(key)) => SecretString::from(key),
        Ok(None) => SecretString::default(),
        Err(e) => {
            tracing::warn!(%e, "key store unavailable; asking without a key");
            SecretString::default()
        }
    }
}

/// A test double for [`KeyStore`]: the facts a test sets, the calls a
/// test inspects. Gated `#[cfg(test)]` like task 157's `Canned`
/// backend — but `pub(crate)` rather than private, because two
/// modules' tests use it: this one's and the app's dialog tests (task
/// 158). Same lib crate, so the gate is visible to both under
/// `cargo test`; production never sees it.
#[cfg(test)]
pub(crate) struct FakeKeyStore {
    inner: Mutex<Fake>,
}

#[cfg(test)]
struct Fake {
    available: bool,
    stored: Option<String>,
    set_keys: Vec<String>,
    deletes: usize,
}

#[cfg(test)]
impl FakeKeyStore {
    /// Available, holding `key`.
    pub(crate) fn with_key(key: &str) -> Self {
        Self::new(true, Some(key.to_owned()))
    }

    /// Available, holding no key.
    pub(crate) fn empty() -> Self {
        Self::new(true, None)
    }

    /// The platform store is unreachable — the graceful state (task
    /// 158): every operation fails, [`KeyStore::available`] is
    /// `false`.
    pub(crate) fn unavailable() -> Self {
        Self::new(false, None)
    }

    fn new(available: bool, stored: Option<String>) -> Self {
        Self {
            inner: Mutex::new(Fake {
                available,
                stored,
                set_keys: Vec::new(),
                deletes: 0,
            }),
        }
    }

    /// The key it holds, after the calls so far.
    pub(crate) fn stored(&self) -> Option<String> {
        self.inner.lock().expect("fake store lock").stored.clone()
    }

    /// The keys passed to [`KeyStore::set`], in order.
    pub(crate) fn set_keys(&self) -> Vec<String> {
        self.inner.lock().expect("fake store lock").set_keys.clone()
    }

    /// How many times [`KeyStore::delete`] ran.
    pub(crate) fn delete_count(&self) -> usize {
        self.inner.lock().expect("fake store lock").deletes
    }
}

#[cfg(test)]
impl KeyStore for FakeKeyStore {
    fn available(&self) -> bool {
        self.inner.lock().expect("fake store lock").available
    }

    fn get(&self) -> Result<Option<String>, KeyStoreError> {
        let fake = self.inner.lock().expect("fake store lock");
        if !fake.available {
            return Err(unavailable());
        }
        Ok(fake.stored.clone())
    }

    fn set(&self, key: &str) -> Result<(), KeyStoreError> {
        let mut fake = self.inner.lock().expect("fake store lock");
        if !fake.available {
            return Err(unavailable());
        }
        fake.stored = Some(key.to_owned());
        fake.set_keys.push(key.to_owned());
        Ok(())
    }

    fn delete(&self) -> Result<(), KeyStoreError> {
        let mut fake = self.inner.lock().expect("fake store lock");
        if !fake.available {
            return Err(unavailable());
        }
        fake.stored = None;
        fake.deletes += 1;
        Ok(())
    }
}

/// The fake's "the keyring is unavailable" error: an I/O error stands
/// in for the platform's — the seam sees the same `KeyStoreError`
/// either way.
#[cfg(test)]
fn unavailable() -> KeyStoreError {
    KeyStoreError::new(std::io::Error::other("the keyring is unavailable"))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use secrecy::ExposeSecret;

    use super::*;

    #[test]
    fn the_env_override_wins_and_a_blank_counts_as_unset() {
        let store = FakeKeyStore::with_key("stored-key");
        assert_eq!(
            resolve_with(&store, Some("env-key".into())).expose_secret(),
            "env-key"
        );
        // A blank env value is no override: the store answers.
        assert_eq!(
            resolve_with(&store, Some("   ".into())).expose_secret(),
            "stored-key"
        );
        assert_eq!(
            resolve_with(&store, Some(String::new())).expose_secret(),
            "stored-key"
        );
    }

    #[test]
    fn the_store_answers_without_an_override() {
        let store = FakeKeyStore::with_key("stored-key");
        assert_eq!(resolve_with(&store, None).expose_secret(), "stored-key");
    }

    #[test]
    fn nothing_stored_resolves_to_no_key() {
        // The local-provider case: no env, no stored key — an empty
        // key, never an error.
        let store = FakeKeyStore::empty();
        assert_eq!(resolve_with(&store, None).expose_secret(), "");
    }

    #[test]
    fn an_unavailable_store_degrades_to_no_key() {
        // The graceful state (task 158): the store refuses, the
        // resolution falls back to no key — the chat still runs
        // against local models.
        let store = FakeKeyStore::unavailable();
        assert!(!store.available());
        assert_eq!(resolve_with(&store, None).expose_secret(), "");
        // And an env override still wins over the dead store.
        assert_eq!(
            resolve_with(&store, Some("env-key".into())).expose_secret(),
            "env-key"
        );
    }

    #[test]
    fn resolve_reads_the_process_environment() {
        // `resolve` adds the one-line env read over `resolve_with`
        // (whose branches are all tested above). The process
        // environment decides: with no `OPENAI_API_KEY` set — the
        // test machines' case — it falls through to the store.
        if std::env::var("OPENAI_API_KEY").is_err() {
            let store = FakeKeyStore::with_key("stored-key");
            assert_eq!(resolve(&store).expose_secret(), "stored-key");
        }
    }

    #[test]
    fn the_fake_records_its_calls() {
        // The fake's own semantics, which the app's dialog tests rely
        // on (task 158).
        let store = FakeKeyStore::empty();
        assert_eq!(store.stored(), None);
        store.set("first").expect("fake accepts");
        store.set("second").expect("fake accepts");
        assert_eq!(store.set_keys(), vec!["first", "second"]);
        assert_eq!(store.stored().as_deref(), Some("second"));
        store.delete().expect("fake deletes");
        assert_eq!(store.delete_count(), 1);
        assert_eq!(store.stored(), None);
        // Deleting none is not an error.
        store.delete().expect("fake deletes again");
        assert_eq!(store.delete_count(), 2);
    }

    #[test]
    fn the_fake_unavailable_store_refuses_every_operation() {
        let store = FakeKeyStore::unavailable();
        assert!(store.get().is_err());
        assert!(store.set("key").is_err());
        assert!(store.delete().is_err());
        assert_eq!(store.stored(), None);
    }

    #[test]
    fn the_error_displays_and_chains() {
        let error = KeyStoreError::new(std::io::Error::other("boom"));
        let text = error.to_string();
        assert!(text.contains("key store"), "{text}");
        assert!(text.contains("boom"), "{text}");
        assert!(std::error::Error::source(&error).is_some());
        // The Debug stands in with the message (the inner error is
        // not Debug).
        assert!(format!("{error:?}").contains("boom"));
    }

    #[test]
    fn the_key_never_reaches_a_yaml_file() {
        // Task 158's acceptance: settings and key written side by
        // side — the key goes to the store, the yaml carries the
        // settings and never the key.
        let path =
            std::env::temp_dir().join(format!("provoli-secrets-leak-{}.yaml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let settings = super::super::chat::Settings {
            base_url: "http://localhost:11434/v1".to_owned(),
            model: "llama3".to_owned(),
        };
        super::super::chat::save(&path, &settings);
        let store = FakeKeyStore::empty();
        store.set("sk-secret-key-123").expect("fake accepts");
        let text = std::fs::read_to_string(&path).expect("the yaml was written");
        assert!(
            !text.contains("sk-secret-key-123"),
            "the key leaked into the yaml: {text}"
        );
        assert!(text.contains("localhost"), "{text}");
        // The settings round-trip untouched beside the store's key.
        assert_eq!(super::super::chat::load(&path), settings);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_stores_are_send_and_sync_for_the_seam() {
        // The `KeyStore` supertrait needs it; pinned here so the
        // app's `Arc<dyn KeyStore>` coercion never surprises (task
        // 157's precedent). Constructing the real store touches
        // nothing — the platform store initializes lazily, on first
        // use — so no test here reaches D-Bus.
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<KeyringStore>();
        assert_send_sync::<FakeKeyStore>();
        let _store: Arc<dyn KeyStore> = Arc::new(KeyringStore::new());
    }
}
