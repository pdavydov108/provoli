//! The interface's theme values (task 101): the spacing scale the
//! density-driven spacing reads from (task 098), now sourced from
//! libcosmic's active theme. Task 101 replaced the v1 theme files' RON
//! parse and the hand-built iced palette (task 080) with libcosmic's
//! own theme: the process-global active theme — always dark (task 080's
//! decision stands; the app sets it from `Settings` at boot) — is now
//! the single source of the interface font, the colors, and this
//! scale, so the UI reads them instead of re-resolving them.

/// The active theme's spacing scale (task 098): the density-driven
/// values read it, so the interface's density follows the system's
/// setting. The scale's fields are device-independent pixels as `u16`;
/// the call sites cast to `f32` where a layout value is wanted.
pub fn spacing() -> cosmic::cosmic_theme::Spacing {
    cosmic::theme::spacing()
}
