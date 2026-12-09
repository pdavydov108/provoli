//! The yaml file mechanics the app's persistence stores share (task
//! 149): the config path under `$HOME/.config/provoli`, the read
//! policy (a missing file is silent, an unreadable or corrupt file is
//! logged — both load as the default), the write recipe (create the
//! parent directory, log a failure), and the UTF-8 key guard. The
//! stores (`recents`, `state`, `user_bookmarks`) keep their own
//! shapes and public APIs; this module owns the file handling they
//! all had in copy.

use std::path::{Path, PathBuf};

use noyalib::compat::serde_yaml;

/// The store file `name` under `$HOME/.config/provoli/`. With `HOME`
/// unset (never, on a Linux desktop) the path is CWD-relative.
pub(super) fn default_file(name: &str) -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/provoli").join(name)
}

/// The yaml store in `file`, or `T::default()` when it holds none:
/// a missing file or directory is silent; an unreadable file is
/// logged; an empty (or whitespace-only) file holds no entries; a
/// parse error is logged. The log messages name the store (`name`,
/// e.g. "recents").
pub(super) fn read_yaml<T>(file: &Path, name: &str) -> T
where
    T: Default + serde::de::DeserializeOwned + 'static,
{
    let text = match std::fs::read_to_string(file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return T::default(),
        Err(e) => {
            tracing::error!(%e, path = %file.display(), "failed to read {} file", name);
            return T::default();
        }
    };
    let text = text.trim();
    if text.is_empty() {
        return T::default();
    }
    match serde_yaml::from_str::<T>(text) {
        Ok(value) => value,
        Err(e) => {
            tracing::error!(%e, "failed to parse {} file", name);
            T::default()
        }
    }
}

/// Serialize `value` as yaml and write it to `file`, creating the
/// parent directory if needed. A serialization or write error is
/// logged; `file` is left as it was. The log messages name the store
/// (`name`, e.g. "recents").
pub(super) fn write_yaml<T>(file: &Path, name: &str, value: &T)
where
    T: serde::ser::Serialize,
{
    let text = match serde_yaml::to_string(value) {
        Ok(text) => text,
        Err(e) => {
            tracing::error!(%e, "failed to serialize {} file", name);
            return;
        }
    };
    write(file, name, &text);
}

/// Write `text` to `file`, creating the parent directory if needed. A
/// write error is logged.
fn write(file: &Path, name: &str, text: &str) {
    let Some(parent) = file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    else {
        if let Err(e) = std::fs::write(file, text) {
            tracing::error!(%e, path = %file.display(), "failed to write {} file", name);
        }
        return;
    };
    if let Err(e) = std::fs::create_dir_all(parent) {
        tracing::error!(%e, path = %file.display(), "failed to create {} directory", name);
        return;
    }
    if let Err(e) = std::fs::write(file, text) {
        tracing::error!(%e, path = %file.display(), "failed to write {} file", name);
    }
}

/// The yaml key for `path` — its string, when the path is valid UTF-8
/// (a path that is not cannot be stored in yaml). Otherwise a logged
/// error names the store (`subject`, e.g. "recents") and the `action`
/// that will not happen ("recorded", "removed", …), and the result is
/// `None`: the caller leaves `file` untouched.
pub(super) fn store_key<'a>(path: &'a Path, subject: &str, action: &str) -> Option<&'a str> {
    match path.to_str() {
        Some(key) => Some(key),
        None => {
            tracing::error!(
                path = %path.display(),
                "{} path is not valid UTF-8; not {}",
                subject,
                action
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store file in the system temp dir, unique to `test`, never
    /// the real `$HOME` — removed first (a leftover from a crashed
    /// run) and after the test.
    fn temp_file(test: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("provoli-store-{test}-{}.yaml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        path
    }

    fn finish(path: &Path) {
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn store_round_trips_through_write_and_read() {
        let path = temp_file("round-trip");
        let entries = vec![PathBuf::from("/tmp/provoli-a.pdf")];
        write_yaml(&path, "recents", &entries);
        assert_eq!(read_yaml::<Vec<PathBuf>>(&path, "recents"), entries);
        finish(&path);
    }

    #[test]
    fn store_missing_and_empty_files_load_the_default() {
        let path = temp_file("defaults");
        // Missing: the default, silently.
        assert_eq!(
            read_yaml::<Vec<PathBuf>>(&path, "recents"),
            Vec::<PathBuf>::new()
        );
        // Empty and whitespace-only: the default, no entries.
        std::fs::write(&path, b"  \n").expect("file writes");
        assert_eq!(
            read_yaml::<Vec<PathBuf>>(&path, "recents"),
            Vec::<PathBuf>::new()
        );
        finish(&path);
    }

    #[test]
    fn store_corrupt_file_loads_the_default() {
        let path = temp_file("corrupt");
        std::fs::write(&path, b"not: [a valid store file").expect("corrupt file writes");
        assert_eq!(
            read_yaml::<Vec<PathBuf>>(&path, "recents"),
            Vec::<PathBuf>::new()
        );
        finish(&path);
    }

    #[test]
    fn store_write_creates_the_parent_directory() {
        let path = std::env::temp_dir().join(format!(
            "provoli-store-dir-{}-new-dir/recents.yaml",
            std::process::id()
        ));
        write_yaml(&path, "recents", &vec![PathBuf::from("/tmp/provoli-a.pdf")]);
        assert!(!read_yaml::<Vec<PathBuf>>(&path, "recents").is_empty());
        let _ = std::fs::remove_dir_all(path.parent().expect("parent dir"));
    }

    #[test]
    fn store_key_passes_utf8_and_refuses_non_utf8() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let valid = Path::new("/tmp/provoli-a.pdf");
        assert_eq!(
            store_key(valid, "recents", "recorded"),
            Some("/tmp/provoli-a.pdf")
        );
        // A filename with an invalid UTF-8 byte (legal on Linux):
        // the guard reports it, the caller skips the write.
        let invalid = Path::new(OsStr::from_bytes(b"/tmp/provoli-\xff.pdf"));
        assert_eq!(store_key(invalid, "recents", "recorded"), None);
    }

    #[test]
    fn store_default_file_is_under_the_config_dir() {
        let default = default_file("recents.yaml");
        assert!(
            default.ends_with(".config/provoli/recents.yaml"),
            "default is under $HOME: {default:?}"
        );
    }
}
