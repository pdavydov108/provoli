## iced
- pure rust
- works well on linux
- has ui testing framework
- clear code structure
- Cosmic DE uses it
- `image` feature enabled 2026-11-30 (task 005, user-approved): the `Image` widget is non-default; enables the `image` crate (already in the tree via pdf_oxide's rendering feature)

## tracing
- popular rust logging library
- configurable
- well known

## tracing-subscriber
- official tracing subscriber (same maintainers)
- needed for task 001: a subscriber is required for `tracing::info!` to reach stdout
- pure rust, minimal
- approved by user 2026-11-30 (task 001 said "no new deps" but its acceptance requires a subscriber)

## pdf_oxide
- has search capabilities
- pure rust, all dependencies are pure rust
- tested on a large number of documents
- has good performance
- `rendering` feature enabled 2026-11-30 (task 004, user-approved): page rasterization to RGBA via its built-in renderer; pulls tiny-skia, fast_image_resize, system-fonts, hayro-jbig2, hayro-jpeg2000 (all pure rust)

## Screenshot tooling
- cosmic-screenshot (non-interactive, via xdg-desktop-portal) chosen 2026-11-30 (task 039, user-approved) over grim for agent-driven visual verification
- verified on this machine (Niri, Wayland): `cosmic-screenshot --interactive=false --notify=false --save-dir /tmp/opencode/shots` captures in ~1s and names the file itself
- grim kept as the documented fallback in justfile comments for machines without the portal
- screenshots live in /tmp/opencode/shots (never committed); they supplement tests, never replace `just check`
