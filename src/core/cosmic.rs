//! Reading the COSMIC DE theme files (task 080): the theme mode, and the
//! role color files in the system's config dir. Parsed into plain f32
//! components — no UI types, per the core's separation; the UI maps the
//! result to an `iced::Theme`.

use std::collections::BTreeMap;
use std::path::Path;

/// One COSMIC theme role's color components, as plain floats in 0..1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CosmicColor {
    /// The red component.
    pub red: f32,
    /// The green component.
    pub green: f32,
    /// The blue component.
    pub blue: f32,
    /// The alpha component.
    pub alpha: f32,
}

/// The COSMIC theme the system runs with (task 080): whether it is dark,
/// and the role colors that parsed from its v1 files.
#[derive(Debug, Clone, PartialEq)]
pub struct CosmicTheme {
    /// The system's theme mode (`is_dark` file; dark while it is
    /// missing or unreadable — the COSMIC default).
    pub is_dark: bool,
    /// The parsed role colors, by role name; roles whose files are
    /// missing or hold no color tuple are simply absent.
    pub colors: BTreeMap<String, CosmicColor>,
}

/// The role files this reader knows (task 080). `corner_radii` holds
/// radius values, not a color tuple, so it never parses to a role
/// color and is absent from the result (tolerated).
const ROLES: [&str; 6] = [
    "background",
    "button",
    "accent",
    "icon_button",
    "text_button",
    "corner_radii",
];

/// Read the COSMIC theme under `config_dir`: the mode file at
/// `cosmic/com.system76.CosmicTheme.Mode/v1/is_dark`, and the roles at
/// `cosmic/com.system76.CosmicTheme.{Dark,Light}/v1/<role>` (the dir of
/// the mode the system runs). `None` while the `cosmic` config dir — or
/// the mode's `v1` dir — is missing; a missing role file is tolerated.
pub fn load(config_dir: &Path) -> Option<CosmicTheme> {
    let cosmic = config_dir.join("cosmic");
    if !cosmic.is_dir() {
        return None;
    }
    let is_dark = is_dark(&cosmic);
    let mode = cosmic.join(if is_dark {
        "com.system76.CosmicTheme.Dark"
    } else {
        "com.system76.CosmicTheme.Light"
    });
    let v1 = mode.join("v1");
    if !v1.is_dir() {
        return None;
    }
    let mut colors = BTreeMap::new();
    for role in ROLES {
        if let Some(color) = read_role(&v1.join(role)) {
            colors.insert(role.to_string(), color);
        }
    }
    Some(CosmicTheme { is_dark, colors })
}

/// The system's theme mode: the `is_dark` file's `true`/`false`. Dark
/// while the file is missing or unreadable — the COSMIC default, and
/// Provoli's own (task 080).
fn is_dark(cosmic: &Path) -> bool {
    let file = cosmic.join("com.system76.CosmicTheme.Mode/v1/is_dark");
    match std::fs::read_to_string(&file) {
        Ok(text) => text.trim() != "false",
        Err(_) => true,
    }
}

/// One role file: its first color tuple's components, or `None` while
/// the file is missing, unreadable, or holds no color tuple (the
/// `corner_radii` case).
fn read_role(file: &Path) -> Option<CosmicColor> {
    let text = std::fs::read_to_string(file).ok()?;
    Some(CosmicColor {
        red: component(&text, "red")?,
        green: component(&text, "green")?,
        blue: component(&text, "blue")?,
        alpha: component(&text, "alpha")?,
    })
}

/// The first `key: <float>` value in a role file — the first color
/// tuple's (the `base` one) component for `key`. `None` while the key is
/// absent or its value does not parse as a float.
fn component(text: &str, key: &str) -> Option<f32> {
    let start = text.find(&format!("{key}:"))? + key.len() + 1;
    let digits = text[start..]
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
        .collect::<String>();
    digits.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// A temp config dir for `name`, fresh: one sub-dir per test under
    /// the process-wide temp dir (the store-file precedent), cleared
    /// first so a rerun starts empty.
    fn fixture_config_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("provoli-cosmic-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture config dir");
        dir
    }

    /// Write a dark COSMIC theme into `dir` with the given accent file
    /// contents.
    fn write_cosmic(dir: &Path, accent: &str) {
        let mode = dir.join("cosmic/com.system76.CosmicTheme.Mode/v1");
        std::fs::create_dir_all(&mode).expect("mode dir");
        std::fs::write(mode.join("is_dark"), "true").expect("is_dark");
        let dark = dir.join("cosmic/com.system76.CosmicTheme.Dark/v1");
        std::fs::create_dir_all(&dark).expect("dark dir");
        std::fs::write(dark.join("accent"), accent).expect("accent");
        std::fs::write(
            dark.join("background"),
            "( base: ( red: 0.15686275, green: 0.15686275, blue: 0.15686275, alpha: 1.0 ) )",
        )
        .expect("background");
    }

    #[test]
    fn load_parses_the_mode_and_role_files() {
        let dir = fixture_config_dir("parsed");
        write_cosmic(
            &dir,
            "( base: ( red: 0.40784314, green: 0.6156863, blue: 0.4156863, alpha: 1.0 ),\n\
              hover: ( red: 0.40670434, green: 0.5695239, blue: 0.40780106, alpha: 1.0 ) )",
        );

        let theme = load(&dir).expect("the fixture dir loads");
        assert!(theme.is_dark, "is_dark reads the mode file");
        assert_eq!(
            theme.colors.get("accent"),
            Some(&CosmicColor {
                red: 0.40784314,
                green: 0.6156863,
                blue: 0.4156863,
                alpha: 1.0,
            }),
            "the accent is the base tuple, not the hover one"
        );
        assert_eq!(
            theme.colors.get("background"),
            Some(&CosmicColor {
                red: 0.15686275,
                green: 0.15686275,
                blue: 0.15686275,
                alpha: 1.0,
            })
        );
        assert!(
            !theme.colors.contains_key("button"),
            "a missing role file is tolerated"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_config_dir_is_none() {
        let dir = fixture_config_dir("missing");
        // The dir exists but has no `cosmic` subdir: nothing to load.
        assert!(load(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_mode_dir_is_none() {
        let dir = fixture_config_dir("no-mode-dir");
        let mode = dir.join("cosmic/com.system76.CosmicTheme.Mode/v1");
        std::fs::create_dir_all(&mode).expect("mode dir");
        std::fs::write(mode.join("is_dark"), "true").expect("is_dark");
        // The Dark v1 dir is missing: the whole load is None.
        assert!(load(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_missing_is_dark_defaults_to_dark() {
        let dir = fixture_config_dir("no-is-dark");
        let dark = dir.join("cosmic/com.system76.CosmicTheme.Dark/v1");
        std::fs::create_dir_all(&dark).expect("dark dir");
        std::fs::write(
            dark.join("accent"),
            "( base: ( red: 0.1, green: 0.2, blue: 0.3, alpha: 1.0 ) )",
        )
        .expect("accent");

        let theme = load(&dir).expect("the fixture dir loads");
        assert!(theme.is_dark, "missing is_dark defaults to dark");
        assert_eq!(theme.colors.get("accent").unwrap().red, 0.1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_light_mode_reads_the_light_dir() {
        let dir = fixture_config_dir("light");
        let mode = dir.join("cosmic/com.system76.CosmicTheme.Mode/v1");
        std::fs::create_dir_all(&mode).expect("mode dir");
        std::fs::write(mode.join("is_dark"), "false").expect("is_dark");
        let light = dir.join("cosmic/com.system76.CosmicTheme.Light/v1");
        std::fs::create_dir_all(&light).expect("light dir");
        std::fs::write(
            light.join("accent"),
            "( base: ( red: 0.3, green: 0.4, blue: 0.5, alpha: 1.0 ) )",
        )
        .expect("accent");

        let theme = load(&dir).expect("the fixture dir loads");
        assert!(!theme.is_dark, "the mode file says light");
        assert_eq!(
            theme.colors.get("accent").unwrap().green,
            0.4,
            "the light dir's accent is read"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
