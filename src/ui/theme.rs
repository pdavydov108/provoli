//! The app's iced theme (task 080): Provoli's flat gray palette, with
//! the system's COSMIC DE colors substituted in while the system runs
//! dark — the window chrome, buttons, inputs and scrollbars stop reading
//! as iced's default blue-purple. The core's parsed theme is the only
//! input; the mapping to `iced::Theme` lives here, in the UI.

use std::path::{Path, PathBuf};

use iced::Color;
use iced::theme::{Palette, Theme};

use crate::core::cosmic::{self, CosmicColor};

/// The iced theme the app runs with: loaded once at boot, before the
/// window exists (main.rs) — the theme is static, so the COSMIC files
/// are read a single time.
pub fn app_theme() -> Theme {
    build_theme(cosmic::load(&config_dir()))
}

/// The config dir the COSMIC theme files live under: `$XDG_CONFIG_HOME`
/// while set, else `$HOME/.config`.
fn config_dir() -> PathBuf {
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(dir) if !dir.is_empty() => PathBuf::from(dir),
        _ => std::env::var_os("HOME")
            .map(|home| Path::new(&home).join(".config"))
            .unwrap_or_default(),
    }
}

/// The theme for the COSMIC theme `load` found, if any: the built-in
/// dark palette, with the system's background and accent colors
/// substituted while the system is dark. A light system, or missing and
/// unparseable files, keep the built-in palette — Provoli stays dark.
/// The text color is always the built-in one: the COSMIC v1 files carry
/// no text role.
pub(crate) fn build_theme(cosmic: Option<cosmic::CosmicTheme>) -> Theme {
    let palette = match cosmic {
        Some(theme) if theme.is_dark => Palette {
            background: theme
                .colors
                .get("background")
                .copied()
                .map(color)
                .unwrap_or(DARK_PALETTE.background),
            primary: theme
                .colors
                .get("accent")
                .copied()
                .map(color)
                .unwrap_or(DARK_PALETTE.primary),
            ..DARK_PALETTE
        },
        _ => DARK_PALETTE,
    };
    Theme::custom("provoli", palette)
}

/// A parsed COSMIC color as an iced color: plain floats in 0..1, as
/// `Color::from_rgba` takes them.
fn color(cosmic: CosmicColor) -> Color {
    Color::from_rgba(cosmic.red, cosmic.green, cosmic.blue, cosmic.alpha)
}

/// The built-in dark palette: the grays in docs/agents/design.md — the
/// pane background, the muted and bright text colors — with a neutral
/// gray primary, so the chrome that uses it (buttons, inputs) never
/// reads as iced's default blue-purple. The unused state colors are the
/// muted gray: the UI has no success/warning/danger elements.
const DARK_PALETTE: Palette = Palette {
    background: Color::from_rgb8(0x24, 0x24, 0x24),
    text: Color::from_rgb8(0xe0, 0xe0, 0xe0),
    primary: Color::from_rgb8(0x4a, 0x4a, 0x4a),
    success: Color::from_rgb8(0x8f, 0x8f, 0x8f),
    warning: Color::from_rgb8(0x8f, 0x8f, 0x8f),
    danger: Color::from_rgb8(0x8f, 0x8f, 0x8f),
};

#[cfg(test)]
mod tests {
    use super::*;

    /// A temp config dir for `name`, fresh: one sub-dir per test under
    /// the process-wide temp dir (the store-file precedent), cleared
    /// first so a rerun starts empty.
    fn fixture_config_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("provoli-theme-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture config dir");
        dir
    }

    /// Write a dark COSMIC theme with the given accent file contents
    /// into `dir`.
    fn write_cosmic(dir: &Path, accent: &str) {
        let mode = dir.join("cosmic/com.system76.CosmicTheme.Mode/v1");
        std::fs::create_dir_all(&mode).expect("mode dir");
        std::fs::write(mode.join("is_dark"), "true").expect("is_dark");
        let dark = dir.join("cosmic/com.system76.CosmicTheme.Dark/v1");
        std::fs::create_dir_all(&dark).expect("dark dir");
        std::fs::write(dark.join("accent"), accent).expect("accent");
    }

    /// The theme's primary is the accent color parsed from the fixture's
    /// `v1/accent` file (acceptance), and the built-in palette is
    /// untouched in its other slots.
    #[test]
    fn fixture_config_dir_loads_the_cosmic_accent_as_primary() {
        let dir = fixture_config_dir("cosmic");
        write_cosmic(
            &dir,
            "( base: ( red: 0.40784314, green: 0.6156863, blue: 0.4156863, alpha: 1.0 ) )",
        );

        let palette = build_theme(cosmic::load(&dir)).palette();
        assert_eq!(
            palette.primary,
            Color::from_rgba(0.40784314, 0.6156863, 0.4156863, 1.0),
            "the primary is the parsed accent"
        );
        assert_eq!(
            palette.text, DARK_PALETTE.text,
            "the text color is always the built-in one"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An empty config dir loads nothing and the theme is the built-in
    /// dark palette, without panicking (acceptance).
    #[test]
    fn empty_config_dir_keeps_the_built_in_dark_palette() {
        let dir = fixture_config_dir("empty");

        let theme = build_theme(cosmic::load(&dir));
        let palette = theme.palette();
        assert_eq!(palette.background, DARK_PALETTE.background);
        assert_eq!(palette.primary, DARK_PALETTE.primary);
        assert_eq!(theme.palette(), palette, "the palette is stable");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A light system keeps the built-in dark palette: Provoli stays
    /// dark, whatever the system's light colors are.
    #[test]
    fn light_system_keeps_the_built_in_dark_palette() {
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

        let palette = build_theme(cosmic::load(&dir)).palette();
        assert_eq!(
            palette.primary, DARK_PALETTE.primary,
            "the light accent is not used"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
