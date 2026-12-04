//! The app's iced theme (task 080): Provoli's flat gray palette, with
//! the system's COSMIC DE colors substituted in while the system runs
//! dark — the window chrome, buttons, inputs and scrollbars stop reading
//! as iced's default blue-purple. The core's parsed theme is the only
//! input; the mapping to `iced::Theme` lives here, in the UI. Task 090
//! resolves the rest of the token set to the UI's own values here as
//! well: the interface font and the file-menu border, hover and radius.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use iced::Color;
use iced::font::{Family, Font, Stretch, Weight};
use iced::theme::{Palette, Theme};

use crate::core::cosmic::{self, CosmicColor};

/// The COSMIC theme the app runs with, loaded once (task 080): the
/// theme is static, so the config files are read a single time.
static COSMIC: LazyLock<Option<cosmic::CosmicTheme>> =
    LazyLock::new(|| cosmic::load(&config_dir()));

/// The iced theme the app runs with: loaded once at boot, before the
/// window exists (main.rs) — the theme is static, so the COSMIC files
/// are read a single time.
pub fn app_theme() -> Theme {
    build_theme(COSMIC.as_ref())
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

/// The UI tokens task 090 resolves from the loaded COSMIC theme, once:
/// the interface font and the file-menu values. The theme is static, so
/// the tokens are static.
pub(crate) struct Tokens {
    /// The interface font: the theme's `FontConfig` family, weight and
    /// style — the COSMIC default, "Open Sans" regular, while the theme
    /// (or its font file) is absent.
    pub font: Font,
    /// The file menu's panel border color: the `primary` container's
    /// `divider`, the built-in highlight while the theme (or its
    /// container) is absent.
    pub menu_divider: Color,
    /// The file menu rows' hover fill: the `primary` container's
    /// `component.hover`, the built-in highlight while the theme (or
    /// its container) is absent.
    pub menu_hover: Color,
    /// The file menu rows' corner radius: the `radius_s` scale value,
    /// the built-in value (none) while the theme (or its scale) is
    /// absent.
    pub menu_radius: f32,
}

static TOKENS: LazyLock<Tokens> = LazyLock::new(|| {
    let theme = COSMIC.as_ref();
    Tokens {
        font: font_of(theme),
        menu_divider: menu_divider_of(theme),
        menu_hover: menu_hover_of(theme),
        menu_radius: menu_radius_of(theme),
    }
});

/// The resolved UI tokens (task 090): the interface font and the
/// file-menu values, loaded with the theme.
pub(crate) fn tokens() -> &'static Tokens {
    &TOKENS
}

/// The interface font of the loaded theme (task 090): the theme's
/// `FontConfig` family, weight and style — the COSMIC defaults while
/// the theme is absent. The family is the one `String` the theme holds
/// that outlives nothing; the theme is loaded once and never reloaded,
/// so it is leaked to the `'static` lifetime `Family::Name` needs.
fn font_of(theme: Option<&cosmic::CosmicTheme>) -> Font {
    let Some(theme) = theme else {
        return Font {
            family: Family::Name(DEFAULT_FONT_FAMILY),
            ..Font::DEFAULT
        };
    };
    let config = &theme.font;
    Font {
        family: Family::Name(Box::leak(config.family.clone().into_boxed_str())),
        weight: weight_of(config.weight),
        stretch: Stretch::Normal,
        style: style_of(&config.style),
    }
}

/// The iced weight of a `FontConfig` weight (0..1000): the named
/// variant of its hundred, clamped.
fn weight_of(weight: u16) -> Weight {
    match weight.clamp(100, 900) / 100 {
        1 => Weight::Thin,
        2 => Weight::ExtraLight,
        3 => Weight::Light,
        4 => Weight::Normal,
        5 => Weight::Medium,
        6 => Weight::Semibold,
        7 => Weight::Bold,
        8 => Weight::ExtraBold,
        _ => Weight::Black,
    }
}

/// The iced style of a `FontConfig` style name: `italic` italic,
/// anything else upright.
fn style_of(style: &str) -> iced::font::Style {
    match style {
        "italic" => iced::font::Style::Italic,
        _ => iced::font::Style::Normal,
    }
}

/// The file menu's panel border color (task 090): the `primary`
/// container's `divider`, the pane's neutral highlight while the theme
/// (or its container) is absent.
fn menu_divider_of(theme: Option<&cosmic::CosmicTheme>) -> Color {
    theme
        .and_then(|theme| theme.primary.as_ref())
        .map(|container| color(container.divider))
        .unwrap_or(super::HIGHLIGHT_COLOR)
}

/// The file menu rows' hover fill (task 090): the `primary` container's
/// `component.hover`, the pane's neutral highlight while the theme (or
/// its container) is absent.
fn menu_hover_of(theme: Option<&cosmic::CosmicTheme>) -> Color {
    theme
        .and_then(|theme| theme.primary.as_ref())
        .map(|container| color(container.component.hover))
        .unwrap_or(super::HIGHLIGHT_COLOR)
}

/// The file menu rows' corner radius (task 090): the `radius_s` scale
/// value, the built-in value — none — while the theme (or its scale) is
/// absent.
fn menu_radius_of(theme: Option<&cosmic::CosmicTheme>) -> f32 {
    theme
        .and_then(|theme| theme.corner_radii.as_ref())
        .map(|radii| radii.radius_s.value)
        .unwrap_or(0.0)
}

/// The theme for the COSMIC theme `load` found, if any: the built-in
/// dark palette, with the system's background and accent colors
/// substituted while the system is dark. A light system, or missing and
/// unparseable files, keep the built-in palette — Provoli stays dark.
/// The text color is always the built-in one: the COSMIC v1 files carry
/// no text role.
pub(crate) fn build_theme(cosmic: Option<&cosmic::CosmicTheme>) -> Theme {
    let palette = match cosmic {
        Some(theme) if theme.is_dark => Palette {
            background: theme
                .background
                .as_ref()
                .map(|container| color(container.base))
                .unwrap_or(DARK_PALETTE.background),
            primary: theme
                .accent
                .as_ref()
                .map(|component| color(component.base))
                .unwrap_or(DARK_PALETTE.primary),
            ..DARK_PALETTE
        },
        _ => DARK_PALETTE,
    };
    Theme::custom("provoli", palette)
}

/// A parsed COSMIC color as an iced color: plain floats in 0..1, as
/// `Color::from_rgba` takes them.
pub(crate) fn color(cosmic: CosmicColor) -> Color {
    Color::from_rgba(cosmic.red, cosmic.green, cosmic.blue, cosmic.alpha)
}

/// The COSMIC default interface font family (matching
/// `core::cosmic::FontConfig`'s default): the v1 files carry no font
/// file on the reference machine, so this is what the UI renders.
const DEFAULT_FONT_FAMILY: &str = "Open Sans";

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

        let palette = build_theme(cosmic::load(&dir).as_ref()).palette();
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

        let theme = build_theme(cosmic::load(&dir).as_ref());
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

        let palette = build_theme(cosmic::load(&dir).as_ref()).palette();
        assert_eq!(
            palette.primary, DARK_PALETTE.primary,
            "the light accent is not used"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Without a theme, the interface font is the COSMIC default:
    /// "Open Sans", regular weight, upright.
    #[test]
    fn font_defaults_to_open_sans_without_a_theme() {
        let font = font_of(None);
        assert_eq!(font.family, Family::Name("Open Sans"), "the default family");
        assert_eq!(font.weight, Weight::Normal, "the regular weight");
        assert_eq!(font.style, iced::font::Style::Normal, "the upright style");
    }

    /// The theme's `font` file sets the interface font's family,
    /// weight and style.
    #[test]
    fn font_reads_the_font_file() {
        let dir = fixture_config_dir("font");
        write_cosmic(
            &dir,
            "( base: ( red: 0.1, green: 0.2, blue: 0.3, alpha: 1.0 ) )",
        );
        let v1 = dir.join("cosmic/com.system76.CosmicTheme.Dark/v1");
        std::fs::write(
            v1.join("font"),
            "( family: \"Fira Sans\", weight: 500, style: \"italic\" )",
        )
        .expect("font");

        let theme = cosmic::load(&dir).expect("the fixture loads");
        let font = font_of(Some(&theme));
        assert_eq!(font.family, Family::Name("Fira Sans"), "the file's family");
        assert_eq!(font.weight, Weight::Medium, "the file's weight");
        assert_eq!(font.style, iced::font::Style::Italic, "the file's style");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file menu's values read the `primary` container's divider
    /// and component hover, and the `radius_s` scale value.
    #[test]
    fn menu_values_read_the_primary_tokens() {
        let dir = fixture_config_dir("menu-tokens");
        let mode = dir.join("cosmic/com.system76.CosmicTheme.Mode/v1");
        std::fs::create_dir_all(&mode).expect("mode dir");
        std::fs::write(mode.join("is_dark"), "true").expect("is_dark");
        let v1 = dir.join("cosmic/com.system76.CosmicTheme.Dark/v1");
        std::fs::create_dir_all(&v1).expect("dark dir");
        std::fs::write(
            v1.join("primary"),
            "( divider: ( red: 0.2, green: 0.3, blue: 0.4, alpha: 1.0 ), component: ( hover: ( red: 0.5, green: 0.6, blue: 0.7, alpha: 1.0 ) ) )",
        )
        .expect("primary");
        std::fs::write(
            v1.join("corner_radii"),
            "( radius_s: (8.0, 8.0, 8.0, 8.0) )",
        )
        .expect("corner_radii");

        let theme = cosmic::load(&dir).expect("the fixture loads");
        assert_eq!(
            menu_divider_of(Some(&theme)),
            Color::from_rgba(0.2, 0.3, 0.4, 1.0),
            "the container's divider is the border color"
        );
        assert_eq!(
            menu_hover_of(Some(&theme)),
            Color::from_rgba(0.5, 0.6, 0.7, 1.0),
            "the container's component hover is the row fill"
        );
        assert_eq!(
            menu_radius_of(Some(&theme)),
            8.0,
            "radius_s is the row radius"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Without a theme, the file menu's values are the built-in ones:
    /// the pane's neutral highlight for the border and the hover, no
    /// rounding.
    #[test]
    fn menu_values_fall_back_without_a_theme() {
        assert_eq!(menu_divider_of(None), crate::ui::HIGHLIGHT_COLOR);
        assert_eq!(menu_hover_of(None), crate::ui::HIGHLIGHT_COLOR);
        assert_eq!(menu_radius_of(None), 0.0);
    }
}
