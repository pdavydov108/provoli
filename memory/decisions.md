## iced
- pure rust
- works well on linux
- has ui testing framework
- clear code structure
- Cosmic DE uses it
- `image` feature enabled 2026-11-30 (task 005, user-approved): the `Image` widget is non-default; enables the `image` crate (already in the tree via pdf_oxide's rendering feature)
- `canvas` feature enabled 2026-11-30 (task 013, reviewer-approved): the `Canvas` widget is the only way in iced 0.14 to draw pixel-exact rectangles over an image (no rectangle widget, no absolute positioning, `Overlay` is menu-only). It adds 6 previously-absent transitive crates to Cargo.lock — `lyon`, `lyon_algorithms`, `lyon_geom`, `lyon_path`, `lyon_tessellation`, `float_next_after` — all pure rust, all part of iced's own optional feature set (no new top-level dependency)

## iced_test (dev-only)
- the headless `Simulator` the UI integration tests (`tests/ui/`) and the `view_builds_layout` tree assertions drive; added 2026-12-01 as a **dev-dependency** (`iced_test = "0.14"`, task 023)
- dev-only, so it does not touch the production binary or the single-binary goal — it is compiled only for the `--test`/`--all-targets` targets
- the iced `tester` feature was considered and rejected: in iced 0.14 it only wires iced's *GUI* record harness into `Application::run` (and pulls a second `rfd 0.16.1` plus `nom`/`png`/`sha2` into the prod binary), while `iced_test` does not re-export the headless `Simulator` — so the feature buys nothing the tests use and costs build weight. The dev-dependency is the direct import path.
- all pure rust (its own deps: `iced_futures`, `iced_program`, `iced_renderer`, `iced_runtime`, `iced_selector`, `nom`, `png`, `sha2`, `thiserror`), matching the existing iced/iced-* tree
- 2026-12-01 (task 024): the `Simulator` tree only finds widgets by `Id` or exact text (`find(&str)` is equality, iced_selector 0.14.0) — an id-less `Canvas` (the highlight overlay, the loading indicators) is an unfindable `Custom` target, and pixel comparison is out of scope. Precedent: such custom-drawn content is asserted at the *state that drives it* (e.g. the `Match` rects `main_view` renders), never by refactoring UI code to add test ids (024's out-of-scope line forbids that)
- 2026-12-01 (task 024): `Simulator` owns a `Drop`, so a `sim` built from `&app` keeps its borrow live to end-of-scope, not last-use — every `sim` used before a later mutable `update` must be scoped in its own `{ }` block

## lib/bin split
- introduced 2026-12-01 (task 023): the crate is now a library (`src/lib.rs` → `pub mod app; pub mod core; pub mod ui;`) plus a thin binary (`src/main.rs` = just `main()`).
- why: `tests/ui/` are integration tests, which link the *library* target — a binary-only crate exposes none of `Message`/`update`/`view`/`boot_with` to them. The split is the only way a UI test can drive the real app headlessly.
- behavior-preserving glue relocation: everything that was in `main.rs` moved verbatim to `src/app.rs` (the bin's test module too, so the 127-test baseline is unchanged); `main.rs` now only runs `provoli::app::{boot, update, view}`. Module layout registered in `docs/agents/architecture.md`.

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

## noyalib
- yaml (de)serialization for the recents file (task 021, which allows exactly one small pure-rust yaml crate); used via its `compat-serde-yaml` feature: `noyalib::compat::serde_yaml::{from_str, to_string}`
- chosen 2026-12-01 (review round 1 — see tasks/done/021.md): pure-rust libyaml port; the locked 0.0.64 declares `unsafe_code = "forbid"` and its dep tree (hashbrown, indexmap, itoa, memchr, rustc-hash, ryu, serde, serde_ignored) is all pure rust, no C build
- rejected: `serde_yml 0.0.13` (initial choice; this index marks it **deprecated** — a thin compat shim that forwards every call to `noyalib` and says "please migrate to noyalib"; depending on the shim was backwards); `serde_yaml_ng 0.10.0` (this index's build depends on `unsafe-libyaml`, a C libyaml binding — violates the pure-rust requirement); `serde_yaml 0.9.x` (unmaintained); `yaml-rust 0.4.x` (unmaintained, no serde)
- the recents file is a plain yaml sequence of paths, so `Vec<PathBuf>` (de)serializes directly; non-UTF-8 paths are rejected by serde's `Path` serializer, so `recents::add` guards them up front (logged, file untouched)

## Dead-code convention (clippy)
- 2026-11-30 (task 011): items deliberately unused until a later task get item-level `#[allow(dead_code, reason = "task NNN …")]`, NOT `#[expect(dead_code)]`. Reason: `just check` lints with `--all-targets`, and in this binary crate tests count as uses — an `expect` is unfulfilled in the test target (tests use the item) while dead_code fires in the non-test target, so `expect` fails one way or the other. Task 010's module-level `#![expect(dead_code)]` worked only by accident (a trait method was dead in both targets) and was replaced; the convention going forward is item-level `allow` with a reason naming the consuming task, removed when that task lands.

## Screenshot tooling
- cosmic-screenshot (non-interactive, via xdg-desktop-portal) chosen 2026-11-30 (task 039, user-approved) over grim for agent-driven visual verification
- verified on this machine (Niri, Wayland): `cosmic-screenshot --interactive=false --notify=false --save-dir /tmp/opencode/shots` captures in ~1s and names the file itself
- grim kept as the documented fallback in justfile comments for machines without the portal
- screenshots live in /tmp/opencode/shots (never committed); they supplement tests, never replace `just check`
- 2026-12-01 (task 040): hardened the recipes per 039's review NITs. `shot` now reports exactly the png its own invocation created (a `.marker` file + `find -newer`), never a concurrently written one, and fails loudly if none appears. `visual` waits for the window by polling the app log for iced_winit's "Window attributes" line (aborting if the app dies, proceeding after a ~15s timeout) instead of a blind sleep; its kill is guarded against a stale pid file by checking `/proc/$pid/comm == provoli`; and on success it prints only the screenshot path (cargo output goes to /tmp/opencode/visual.log, shown only on a failed build). justfile comments live above recipes because `just` echoes recipe-internal comments.

## Core public API: pdf_oxide types (mixed reuse/redefinition)
- 2026-12-01 (task 044; review round 1 of task 010 filed it): conscious decision — keep the mixed convention, with a rule. Reuse a pdf_oxide type in the core public API when it is a plain data type describing a PDF concept; define core's own type when core owns the contract it hands to the UI.
  - `Match.rect` (search.rs) reuses `pdf_oxide::geometry::Rect` — a plain 4×f32 box that names the PDF coordinate system; redefining it would gain nothing.
  - `PageImage` (render.rs) is core's own struct — the RGBA buffer is core's contract with the UI, while pdf_oxide's render output (`width`/`height`/`data`) belongs to its render pipeline.
  - Both respect core's "no UI types" rule. Revisit `Match.rect` if pdf_oxide's geometry type ever gains behavior or changes shape.

## rfd (file picker)
- native file dialog for the "Open file" menu entry (task 020); iced 0.14 has no dialog module (dropped in 0.14 — see tasks/doing/020.md Notes)
- chosen 2026-12-01 by the user, who approved the dependency: `rfd` (Rusty File Dialog, ~50M downloads, MIT) over `file-dialog` (pure-rust xdg-portal wrapper). The task's original `file` suggestion was a red herring — that crate is "File abstractions for async runtimes", not a dialog.
- pinned `rfd = "0.18"` → 0.18.0 (latest, 2026-11-07, rust-version 1.92, edition 2021, MIT; verified against the live crates.io index)
- **user-approved exception to the pure-rust / single-binary goal**: on Linux its default features are `xdg-portal` + `wayland` (no GTK linkage), pulling `libc`, `pollster` (via xdg-portal) and the wayland stack (`wayland-backend`, `wayland-client`, `wayland-protocols`) — libc + D-Bus/wayland, not pure rust. It keeps the binary single: no shared library we link against is required to be present beyond the system D-Bus/wayland the compositor already provides.
- the picker is blocking: main.rs runs it on a background thread and delivers the result to iced via a `futures::channel::oneshot` (iced's re-export — no new dependency) and `Task::perform`, so the event loop never blocks and tests never trigger the picker.
