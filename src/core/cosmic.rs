//! Reading the COSMIC DE theme files (tasks 080, 089): the theme mode,
//! and the full v1 token set — the three layer containers, the twelve
//! role components, the spacing scale, the corner radii and the
//! interface font — from the system's config dir. Parsed into plain
//! f32 values — no UI types, per the core's separation; the UI maps
//! the result to an `iced::Theme`.
//!
//! The token files are parsed whole (one file → one struct). A file
//! that is missing or does not parse leaves its part of the theme
//! absent (`None`); a field missing inside a file holds its default
//! (the zero color, the zero radius, the zero spacing) — the same
//! shape the upstream `cosmic-theme` model uses, since RON 0.12
//! rejects the bare values the v1 files write in `Option` fields.

use std::path::Path;

use serde::de::DeserializeOwned;
use serde::de::Error as _;
use serde::{Deserialize, Deserializer};

/// One COSMIC theme color's components, as plain floats in 0..1. The
/// zero color (all components 0) is the default of a color field
/// missing in its file.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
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

/// The colors of one COSMIC component role: a layer's `component`
/// block and the twelve role files (`accent`, `button`, …). A field
/// missing in the file holds the zero color (task 080's tolerance is
/// at the file level — a missing file is an absent role).
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Component {
    /// The role's base (rest) color.
    pub base: CosmicColor,
    /// The role's hover color.
    pub hover: CosmicColor,
    /// The role's pressed color.
    pub pressed: CosmicColor,
    /// The role's selected color.
    pub selected: CosmicColor,
    /// The text color on the selected color.
    pub selected_text: CosmicColor,
    /// The role's focus color.
    pub focus: CosmicColor,
    /// The role's divider color.
    pub divider: CosmicColor,
    /// The text and icon color on the base color.
    pub on: CosmicColor,
    /// The role's disabled color.
    pub disabled: CosmicColor,
    /// The text and icon color on the disabled color.
    pub on_disabled: CosmicColor,
    /// The role's border color.
    pub border: CosmicColor,
    /// The role's border color while disabled.
    pub disabled_border: CosmicColor,
}

/// One layer container of the COSMIC theme (the `background`,
/// `primary` and `secondary` files): the container's own colors plus
/// the colors of the components drawn on it.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Container {
    /// The container's background color.
    pub base: CosmicColor,
    /// The colors of the components drawn on the container.
    pub component: Component,
    /// The color of dividers in the container.
    pub divider: CosmicColor,
    /// The color of text and icons on the container.
    pub on: CosmicColor,
    /// The color of small widget overlays on the container.
    pub small_widget: CosmicColor,
}

/// One corner radius, in logical px: the v1 files store each radius
/// as a 4-tuple with one entry per corner, all four equal — the
/// parsed value is that radius, and a mixed tuple rejects the file.
/// The zero radius is the default of a radius field missing in its
/// file.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Radius {
    /// The radius, in logical px.
    pub value: f32,
}

impl<'de> Deserialize<'de> for Radius {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let (top, right, bottom, left) = <(f32, f32, f32, f32)>::deserialize(deserializer)?;
        let corners = [top, right, bottom, left];
        if corners.iter().all(|corner| *corner == corners[0]) {
            Ok(Self { value: corners[0] })
        } else {
            Err(D::Error::custom(format!(
                "corner radii must be equal, got {corners:?}"
            )))
        }
    }
}

/// The COSMIC corner-radius scale (the v1 `corner_radii` file): the
/// six radii the file holds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct CornerRadii {
    /// The radius with no rounding.
    pub radius_0: Radius,
    /// The extra-small radius.
    pub radius_xs: Radius,
    /// The small radius.
    pub radius_s: Radius,
    /// The medium radius.
    pub radius_m: Radius,
    /// The large radius.
    pub radius_l: Radius,
    /// The extra-large radius.
    pub radius_xl: Radius,
}

/// The COSMIC spacing scale, in logical px (the v1 `spacing` file); a
/// missing scale value is 0 — `space_none`'s own value.
#[derive(Debug, Clone, Copy, PartialEq, Default, Deserialize)]
#[serde(default)]
pub struct Spacing {
    /// No spacing.
    pub space_none: f32,
    /// The extra-extra-extra-small spacing.
    pub space_xxxs: f32,
    /// The extra-extra-small spacing.
    pub space_xxs: f32,
    /// The extra-small spacing.
    pub space_xs: f32,
    /// The small spacing.
    pub space_s: f32,
    /// The medium spacing.
    pub space_m: f32,
    /// The large spacing.
    pub space_l: f32,
    /// The extra-large spacing.
    pub space_xl: f32,
    /// The extra-extra-large spacing.
    pub space_xxl: f32,
    /// The extra-extra-extra-large spacing.
    pub space_xxxl: f32,
}

/// The interface font: the v1 files carry no `font` file on this
/// machine, so the fields fall back to the COSMIC theme's own
/// defaults — the same font cosmic-files renders here.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default)]
pub struct FontConfig {
    /// The font family name.
    #[serde(default = "FontConfig::default_family")]
    pub family: String,
    /// The font weight, 0..1000 (400 = regular).
    #[serde(default = "FontConfig::default_weight")]
    pub weight: u16,
    /// The font style name ("normal" or "italic").
    #[serde(default = "FontConfig::default_style")]
    pub style: String,
}

impl FontConfig {
    /// The COSMIC default font family.
    pub fn default_family() -> String {
        "Open Sans".to_string()
    }

    /// The regular font weight.
    fn default_weight() -> u16 {
        400
    }

    /// The normal font style.
    fn default_style() -> String {
        "normal".to_string()
    }
}

impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: Self::default_family(),
            weight: Self::default_weight(),
            style: Self::default_style(),
        }
    }
}

/// The COSMIC theme the system runs with (tasks 080, 089): whether it
/// is dark or high-contrast, and the v1 token set parsed from the
/// mode's config dir. Any token file that is missing or unparseable
/// leaves its part absent (`None`); the font is the one part with a
/// built-in default.
#[derive(Debug, Clone, PartialEq)]
pub struct CosmicTheme {
    /// The system's theme mode (the Mode dir's `is_dark` file; dark
    /// while it is missing or unreadable — the COSMIC default).
    pub is_dark: bool,
    /// The high-contrast flag (the mode dir's `is_high_contrast`
    /// file; false while it is missing or unreadable).
    pub is_high_contrast: bool,
    /// The background layer container.
    pub background: Option<Container>,
    /// The primary layer container.
    pub primary: Option<Container>,
    /// The secondary layer container.
    pub secondary: Option<Container>,
    /// The accent role.
    pub accent: Option<Component>,
    /// The button role.
    pub button: Option<Component>,
    /// The icon-button role.
    pub icon_button: Option<Component>,
    /// The text-button role.
    pub text_button: Option<Component>,
    /// The accent-button role.
    pub accent_button: Option<Component>,
    /// The link-button role.
    pub link_button: Option<Component>,
    /// The success role.
    pub success: Option<Component>,
    /// The success-button role.
    pub success_button: Option<Component>,
    /// The warning role.
    pub warning: Option<Component>,
    /// The warning-button role.
    pub warning_button: Option<Component>,
    /// The destructive role.
    pub destructive: Option<Component>,
    /// The destructive-button role.
    pub destructive_button: Option<Component>,
    /// The spacing scale.
    pub spacing: Option<Spacing>,
    /// The corner-radius scale.
    pub corner_radii: Option<CornerRadii>,
    /// The interface font.
    pub font: FontConfig,
}

const MODE_DIR: &str = "com.system76.CosmicTheme.Mode";
const DARK_DIR: &str = "com.system76.CosmicTheme.Dark";
const LIGHT_DIR: &str = "com.system76.CosmicTheme.Light";

/// Read the COSMIC theme under `config_dir`: the mode file at
/// `cosmic/com.system76.CosmicTheme.Mode/v1/is_dark`, and the token
/// files at `cosmic/com.system76.CosmicTheme.{Dark,Light}/v1/` (the
/// dir of the mode the system runs). `None` while the `cosmic` config
/// dir — or the mode's `v1` dir — is missing; a missing or
/// unparseable token file is tolerated (its part is absent or, for
/// the font, default).
pub fn load(config_dir: &Path) -> Option<CosmicTheme> {
    let cosmic = config_dir.join("cosmic");
    if !cosmic.is_dir() {
        return None;
    }
    let is_dark = is_dark(&cosmic);
    let v1 = cosmic
        .join(if is_dark { DARK_DIR } else { LIGHT_DIR })
        .join("v1");
    if !v1.is_dir() {
        return None;
    }
    Some(CosmicTheme {
        is_dark,
        is_high_contrast: flag(&v1.join("is_high_contrast")),
        background: parse(&v1.join("background")),
        primary: parse(&v1.join("primary")),
        secondary: parse(&v1.join("secondary")),
        accent: parse(&v1.join("accent")),
        button: parse(&v1.join("button")),
        icon_button: parse(&v1.join("icon_button")),
        text_button: parse(&v1.join("text_button")),
        accent_button: parse(&v1.join("accent_button")),
        link_button: parse(&v1.join("link_button")),
        success: parse(&v1.join("success")),
        success_button: parse(&v1.join("success_button")),
        warning: parse(&v1.join("warning")),
        warning_button: parse(&v1.join("warning_button")),
        destructive: parse(&v1.join("destructive")),
        destructive_button: parse(&v1.join("destructive_button")),
        spacing: parse(&v1.join("spacing")),
        corner_radii: parse(&v1.join("corner_radii")),
        font: parse(&v1.join("font")).unwrap_or_default(),
    })
}

/// The system's theme mode: the `is_dark` file's `true`/`false`. Dark
/// while the file is missing or unreadable — the COSMIC default, and
/// Provoli's own (task 080).
fn is_dark(cosmic: &Path) -> bool {
    let file = cosmic.join(format!("{MODE_DIR}/v1/is_dark"));
    match std::fs::read_to_string(&file) {
        Ok(text) => text.trim() != "false",
        Err(_) => true,
    }
}

/// A boolean flag file's value (`true`/`false`), `false` while the
/// file is missing or unreadable.
fn flag(path: &Path) -> bool {
    match std::fs::read_to_string(path) {
        Ok(text) => text.trim() == "true",
        Err(_) => false,
    }
}

/// One token file: its RON contents parsed into `T`, or `None` while
/// the file is missing, unreadable, or does not parse (task 080's
/// tolerance).
fn parse<T>(path: &Path) -> Option<T>
where
    T: DeserializeOwned,
{
    let text = std::fs::read_to_string(path).ok()?;
    match ron::from_str(&text) {
        Ok(value) => Some(value),
        Err(err) => {
            tracing::warn!(file = %path.display(), error = %err, "the cosmic theme file does not parse");
            None
        }
    }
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

    /// Write `files` (name → RON contents) under the fixture's dark
    /// v1 dir, with the mode set to dark.
    fn write_dark_theme(dir: &Path, files: &[(&str, &str)]) {
        let mode = dir.join("cosmic/com.system76.CosmicTheme.Mode/v1");
        std::fs::create_dir_all(&mode).expect("mode dir");
        std::fs::write(mode.join("is_dark"), "true").expect("is_dark");
        let v1 = dir.join("cosmic/com.system76.CosmicTheme.Dark/v1");
        std::fs::create_dir_all(&v1).expect("dark dir");
        for (name, contents) in files {
            std::fs::write(v1.join(name), contents).expect(name);
        }
    }

    fn color(red: f32, green: f32, blue: f32, alpha: f32) -> CosmicColor {
        CosmicColor {
            red,
            green,
            blue,
            alpha,
        }
    }

    /// A one-line color tuple, as the v1 files write it.
    fn tuple(red: f32, green: f32, blue: f32, alpha: f32) -> String {
        format!("( red: {red}, green: {green}, blue: {blue}, alpha: {alpha} )")
    }

    #[test]
    fn load_parses_the_mode_and_role_files() {
        let dir = fixture_config_dir("parsed");
        write_dark_theme(
            &dir,
            &[
                (
                    "accent",
                    &format!(
                        "( base: {}, hover: {} )",
                        tuple(0.40784314, 0.6156863, 0.4156863, 1.0),
                        tuple(0.40670434, 0.5695239, 0.40780106, 1.0)
                    ),
                ),
                (
                    "background",
                    &format!(
                        "( base: {} )",
                        tuple(0.15686275, 0.15686275, 0.15686275, 1.0)
                    ),
                ),
            ],
        );

        let theme = load(&dir).expect("the fixture dir loads");
        assert!(theme.is_dark, "is_dark reads the mode file");
        let accent = theme.accent.expect("the accent file parsed");
        assert_eq!(
            accent.base,
            color(0.40784314, 0.6156863, 0.4156863, 1.0),
            "the base tuple is the base color"
        );
        assert_eq!(
            accent.hover,
            color(0.40670434, 0.5695239, 0.40780106, 1.0),
            "the hover tuple is the hover color, not lost to base"
        );
        assert_eq!(
            theme.background.map(|c| c.base),
            Some(color(0.15686275, 0.15686275, 0.15686275, 1.0))
        );
        assert_eq!(theme.button, None, "a missing role file is None");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An unknown key inside a file is silently skipped (serde's
    /// derive, no `deny_unknown_fields`): the file still parses and
    /// its present fields are unchanged — the drift behavior pinned
    /// by tasks/done/089.md's corrected note.
    #[test]
    fn load_ignores_unknown_keys_in_a_file() {
        let dir = fixture_config_dir("unknown-keys");
        write_dark_theme(
            &dir,
            &[(
                "accent",
                &format!(
                    "( base: {}, hover: {}, futuristic_glow: {}, label: \"drift\" )",
                    tuple(0.4, 0.5, 0.6, 1.0),
                    tuple(0.3, 0.4, 0.5, 1.0),
                    tuple(1.0, 1.0, 1.0, 1.0),
                ),
            )],
        );

        let theme = load(&dir).expect("the file still loads with unknown keys");
        let accent = theme.accent.expect("the accent file parsed");
        assert_eq!(
            accent.base,
            color(0.4, 0.5, 0.6, 1.0),
            "a present field is untouched by the unknown keys"
        );
        assert_eq!(
            accent.hover,
            color(0.3, 0.4, 0.5, 1.0),
            "the other present field is untouched too"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_parses_the_layer_containers() {
        let dir = fixture_config_dir("containers");
        write_dark_theme(
            &dir,
            &[(
                "primary",
                &format!(
                    "( base: {}, component: ( base: {}, hover: {} ), divider: {}, on: {}, \
                     small_widget: {} )",
                    tuple(0.1, 0.1, 0.1, 1.0),
                    tuple(0.2, 0.2, 0.2, 1.0),
                    tuple(0.31861994, 0.31861082, 0.31858915, 1.0),
                    tuple(0.4, 0.4, 0.4, 1.0),
                    tuple(0.45, 0.45, 0.45, 1.0),
                    tuple(0.5, 0.5, 0.5, 0.25),
                ),
            )],
        );

        let theme = load(&dir).expect("the fixture dir loads");
        let primary = theme.primary.expect("the primary file parsed");
        assert_eq!(
            primary.component.hover,
            color(0.31861994, 0.31861082, 0.31858915, 1.0),
            "the nested component hover is parsed (acceptance)"
        );
        assert_eq!(primary.base, color(0.1, 0.1, 0.1, 1.0));
        assert_eq!(primary.divider, color(0.4, 0.4, 0.4, 1.0));
        assert_eq!(primary.on, color(0.45, 0.45, 0.45, 1.0));
        assert_eq!(primary.small_widget, color(0.5, 0.5, 0.5, 0.25));
        assert_eq!(theme.background, None, "the absent layer is None");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_parses_spacing_and_corner_radii() {
        let dir = fixture_config_dir("scales");
        write_dark_theme(
            &dir,
            &[
                (
                    "spacing",
                    "( space_none: 0, space_xxxs: 4, space_xxs: 8, space_xs: 12, space_s: 16, \
                     space_m: 24, space_l: 32, space_xl: 48, space_xxl: 64, space_xxxl: 128 )",
                ),
                (
                    "corner_radii",
                    "( radius_0: (0.0, 0.0, 0.0, 0.0), radius_xs: (2.0, 2.0, 2.0, 2.0), \
                     radius_s: (8.0, 8.0, 8.0, 8.0), radius_m: (8.0, 8.0, 8.0, 8.0), \
                     radius_l: (8.0, 8.0, 8.0, 8.0), radius_xl: (8.0, 8.0, 8.0, 8.0) )",
                ),
            ],
        );

        let theme = load(&dir).expect("the fixture dir loads");
        let spacing = theme.spacing.expect("the spacing file parsed");
        assert_eq!(spacing.space_s, 16.0, "the small spacing (acceptance)");
        assert_eq!(spacing.space_xxxs, 4.0);
        assert_eq!(spacing.space_xxxl, 128.0);
        let radii = theme.corner_radii.expect("the corner_radii file parsed");
        assert_eq!(
            radii.radius_s,
            Radius { value: 8.0 },
            "the small radius (acceptance)"
        );
        assert_eq!(radii.radius_0, Radius { value: 0.0 });
        assert_eq!(radii.radius_xl, Radius { value: 8.0 });
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_tolerates_missing_and_partial_files() {
        let dir = fixture_config_dir("partial");
        write_dark_theme(
            &dir,
            &[
                // A role file holding only one of its twelve fields.
                (
                    "accent",
                    &format!("( base: {} )", tuple(0.1, 0.2, 0.3, 1.0)),
                ),
                // A spacing file missing two scale values.
                ("spacing", "( space_xxxs: 4, space_s: 16 )"),
                // A file that is not RON at all.
                ("button", "not a ron file"),
            ],
        );

        let theme = load(&dir).expect("partial files never fail the load");
        let accent = theme.accent.expect("the partial accent parsed");
        assert_eq!(
            accent.base,
            color(0.1, 0.2, 0.3, 1.0),
            "the present field is parsed"
        );
        assert_eq!(
            accent.hover,
            CosmicColor::default(),
            "the absent field holds the zero color (acceptance)"
        );
        let spacing = theme.spacing.expect("the partial spacing parsed");
        assert_eq!(spacing.space_s, 16.0, "the present scale is parsed");
        assert_eq!(spacing.space_xxs, 0.0, "the absent scale is 0");
        assert_eq!(theme.button, None, "an unparseable file is None");
        assert_eq!(theme.secondary, None, "a missing file is None (acceptance)");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_reads_the_high_contrast_flag() {
        let dir = fixture_config_dir("hc-true");
        write_dark_theme(&dir, &[("is_high_contrast", "true")]);
        let theme = load(&dir).expect("the fixture dir loads");
        assert!(theme.is_high_contrast, "the flag file is read");

        let dir = fixture_config_dir("hc-missing");
        write_dark_theme(&dir, &[]);
        let theme = load(&dir).expect("the fixture dir loads");
        assert!(!theme.is_high_contrast, "a missing flag defaults to false");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_defaults_the_font_without_a_font_file() {
        let dir = fixture_config_dir("font-default");
        write_dark_theme(&dir, &[]);

        let theme = load(&dir).expect("the fixture dir loads");
        assert_eq!(
            theme.font,
            FontConfig::default(),
            "no font file: the COSMIC defaults"
        );
        assert_eq!(theme.font.family, "Open Sans");
        assert_eq!(theme.font.weight, 400);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_parses_the_font_file() {
        let dir = fixture_config_dir("font-file");
        write_dark_theme(
            &dir,
            &[(
                "font",
                "( family: \"Fira Sans\", weight: 500, style: \"italic\" )",
            )],
        );

        let theme = load(&dir).expect("the fixture dir loads");
        assert_eq!(theme.font.family, "Fira Sans");
        assert_eq!(theme.font.weight, 500);
        assert_eq!(theme.font.style, "italic");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_rejects_mixed_corner_radii() {
        let dir = fixture_config_dir("radii-mixed");
        write_dark_theme(
            &dir,
            &[("corner_radii", "( radius_s: (8.0, 8.0, 4.0, 8.0) )")],
        );

        let theme = load(&dir).expect("a bad radii file never fails the load");
        assert_eq!(
            theme.corner_radii, None,
            "a mixed 4-tuple rejects the whole file"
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
            format!("( base: {} )", tuple(0.1, 0.2, 0.3, 1.0)),
        )
        .expect("accent");

        let theme = load(&dir).expect("the fixture dir loads");
        assert!(theme.is_dark, "missing is_dark defaults to dark");
        assert_eq!(
            theme.accent.map(|c| c.base),
            Some(color(0.1, 0.2, 0.3, 1.0))
        );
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
            format!("( base: {} )", tuple(0.3, 0.4, 0.5, 1.0)),
        )
        .expect("accent");

        let theme = load(&dir).expect("the fixture dir loads");
        assert!(!theme.is_dark, "the mode file says light");
        assert_eq!(
            theme.accent.map(|c| c.base),
            Some(color(0.3, 0.4, 0.5, 1.0)),
            "the light dir's accent is read"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
