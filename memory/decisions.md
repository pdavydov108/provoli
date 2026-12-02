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

## serde (direct dependency)
- 2026-12-02 (task 062): promoted to a direct dependency — `serde = { version = "1", features = ["derive"] }` — for the `#[derive(Serialize, Deserialize)]` on the layout-state structs in `src/core/state.rs`. Already in the tree via noyalib (which depends on serde 1.0.229 / serde_core / serde_derive), so the `Cargo.lock` diff adds **no new `[[package]]` entries** — only `"serde"` to provoli's own dependency list; "no new dependencies" (no new crates) still holds (the 059 `advanced`-feature precedent: a manifest-level change that pulls in no new crate).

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

## iced_aw (V2, user-approved 2026-12-02)
- for the V2 three-dots file menu (task 065): `iced_aw = { version = "0.14", default-features = false, features = ["menu", "quad"] }`
- why: iced 0.14 has no menu widget at all (verified during task 022); iced_aw is the iced org's own additional-widgets crate and the cleanest reuse candidate — the user asked us to check iced_palace / iced_aw / awesome-iced for reusable widgets to keep the code small
- iced_aw 0.14.1 is built exactly for iced 0.14 (`iced_core ^0.14.0`, `iced_widget ^0.14.2` — matches our lockfile), MIT, all its deps pure rust, and its `menu`/`quad` features add **zero** extra dependencies; its own tests run on iced_test 0.14, so our headless harness should work with it
- rejected 2026-12-02: iced_palace 0.14.0 (0.14-compatible but ~1k lines of decorative text widgets — typewriter/diffused text, capsule — nothing a PDF viewer needs); awesome-iced (a curated link list, archived read-only Nov 2026 — nothing to vendor)
- everything else in V2 uses iced built-ins, verified in the locked 0.14.x sources: `pane_grid::{PaneGrid, Split}` (resizable left pane, task 064), `overlay` (properties popup + search counter, tasks 066/067), `iced::window` tasks `latest()/resize/move_to/resize_events/size/position` (state persistence, task 063)

## V2 design decisions (2026-12-02, planning)
- **user bookmarks are stored externally, never written into the PDF**: the /Outlines tree is embedded file metadata — adding entries means rewriting the user's PDF (new objects, updated xref), a corruption risk no mainstream viewer takes (mupdf/xpdf/chrome all store user bookmarks per-document externally). Store at `$HOME/.config/provoli/bookmarks.yaml`, keyed by file path (same tolerance philosophy as recents). Left pane design (user choice, option a): three modes — Pages / Bookmarks / Outline — switched by icon tabs at the top of the pane (task 069); user bookmarks and the read-only PDF outline are separate modes, not mixed sections
- **layout state at `$HOME/.config/provoli/state.yaml`** (task 062/063): window size/position globally + per-document `{ left_width, zoom }`; on launch the app starts **empty** (no document reopened — user decision), it only restores the layout
- **viewport-driven rendering replaces render-all-up-front** (task 056/057): opening a huge PDF froze the app until every page rendered; now pages render on demand near the viewports, nearest first, with off-screen images evicted to bound memory
- **zoom: main view only**, buttons + Ctrl+wheel (user decision; left view never zooms). Implementation constraint found in the locked sources: iced 0.14 has **no** global mouse/wheel subscription, so Ctrl is tracked via `iced::keyboard::listen()` (`ModifiersChanged`) and the wheel is consumed by a wrapper widget inside the main pane's scrollable (the pattern iced's own `image_viewer` uses for `Event::Mouse(WheelScrolled)`)
- **search behavior**: highlight lifetime is **unchanged** — closing the search clears all highlights (M2 rule, confirmed by the user); the "N of M" indicator moves from the menu bar to an overlay on the main pane (task 067); a case-sensitivity toggle is added (task 071) — pdf_oxide 0.3.78 already has `SearchOptions::with_case_insensitive`, verified in its source

## On-demand rendering: monotone requested sets, one stream per request (task 056, 2026-12-02)
- the per-pane `requested_*` sets are **monotone within a session**: a page is requested at most once per document open, and the sets reset only in `prepare_*`. Consequence: a page whose render **failed** stays pending for the whole session — a `Task::stream` cannot emit a "failed" message, and the sets record request, not success. If re-requesting failures is wanted, 057/058 (eviction / progress) rework this area and should un-mark on failure.
  - **Superseded by task 057 (2026-12-02):** the sets are no longer monotone — off-screen eviction un-requests a page whose rendered image fell outside the keep-window, so a scroll back there renders it again. The failed-render consequence **survives**: eviction only drops rendered pages (`image: Some`), so a page whose render failed is never un-requested and stays pending for the session.
- **one `Task::stream` per request**, not one task per page: `stream::iter(pages).then(per-page render)` renders sequentially in requested (nearest-first) order and emits each page as it lands — deterministic for tests, one task allocation per scroll burst.
- a fully-deduped `Scrolled` report must return **`Task::none()`**, not an empty `Task::batch`: in iced 0.14, `Task::batch` always materializes a stream (`into_stream` → `Some`), so only `none()` can express "nothing happens"; the panes' own confirmation reports (a commanded pane scrolls to where it was told and reports it) must produce nothing, or the two panes scroll each other in a loop.

## Off-screen image eviction: per-pane keep window, evict on report and on render arrival (task 057, 2026-12-02)
- the keep window is **per pane, anchored at the pane's own last reported offset** (new `last_main_offset`; `last_left_offset` already existed): the pages visible at that offset plus `EVICTION_BUFFER` (5) each side, via the shared `visible_pages` — no new geometry. Evicted pages are un-requested **and** dropped (`image: None`), so a scroll back re-renders them (the requested sets record request, not success — the 056 invariant); the layout (pixel sizes) is untouched, so a pane does not move while its images are dropped.
- eviction is triggered on **both** `Scrolled` (the report settles the pane's position) **and** on render arrival (`PageRendered`/`ThumbnailRendered`): the arrival path drops a stale in-flight render that lands past the viewports, so memory stays bounded even while no report is coming (a long render queue plus a fast scroll). Task 059 added **no** zoom trigger: `set_zoom` re-prepares the main pane outright (dropping its images and clearing its requested set), so a zoom is its own reset — the eviction runs on the next `Scrolled` report or render arrival as usual.
- the left pane evicts **only in `Pages` mode**: in `Bookmarks` mode its scrollable holds the bookmark list, whose offset is the list's space, not the thumbnails'.
- the offset is **clamped with `settled_offset` before naming the keep window** (user-approved review fix, 2026-12-02, review round 1): a window resize that makes a pane's content fit its viewport clamps the pane to the top, and iced reports nothing for a non-overflowing scrollable (verified in locked iced_widget 0.14.2, `notify_viewport`), so the last report's offset stays stale — unclamped, it names a keep-window that excludes the pages actually on screen, and they are evicted and never re-requested (a non-overflowing pane reports nothing, so `request_rendering` never runs for it). Pinned by `evict_clamps_a_stale_offset_when_the_pane_stops_overflowing`.

## Main-view zoom: state, top-aligned re-prepare, wrapper widget for Ctrl+wheel (task 059, 2026-12-02)
- zoom is **state on `App`** (`zoom: f32`, default 2.0, clamped 0.5–4.0, additive `ZOOM_STEP` 0.25 — exact in binary, so 100% = 1.0 is reachable and `ZOOM_RESET` lands on it); the `PAGE_SCALE` const is gone, and every page-size consumer (`page_sizes`, highlight scaling, scroll math) takes the value. `load` resets it via `Self::new()`; persistence is task 063.
- `set_zoom` returns `Option<(Vec<usize>, f32)>` — `None` (a no-op: no document, or the scale did not move, e.g. a step at a clamp or a 100% already at 100%) vs. `Some((pages, offset))`. It re-prepares the **main pane only** at the new scale, restores `current_page` (prepare resets it to 0), and returns the viewport range re-requested via `request_rendering`. The **left pane never zooms**: no thumbnail re-prepare, no left command.
- the re-prepare **drops the main pane's images outright** (the re-prepare clears `requested_pages`), so a zoom is its own reset — no new eviction trigger (see the 057 section). The returned `offset` is `page_tops(Main)[current]`, i.e. **top-aligned** (the panes' sync convention): a centered offset's confirmation report would name the page *above* and desync the panes. The `Zoom` arm batches `command_scroll(Main, offset)` with the render task; the confirmation report dedupes on the existing `page == current_page` check, so no sync loop. Stale in-flight renders at the old scale are benign (contain-fit, briefly blurry, overwritten by the re-requested renders).
- Ctrl+wheel is consumed by a **wrapper widget** (`ZoomWheel`) around the main pane's scrollable, tracking `ctrl` in its own tree node (`tree::Tag::of` / `tree::State::new` — state persists across view rebuilds while the tag is stable). It needs **no subscription**: in 0.14 every widget's `update` receives every event (top-down dispatch, verified in the locked `iced_runtime` `user_interface.rs`), so the wrapper's `update` sees `ModifiersChanged` without any `keyboard::listen()` / `.subscription(...)` in `src/main.rs` (out of scope anyway). On `WheelScrolled` with Ctrl held, cursor over the bounds, and y ≠ 0 it publishes the zoom, calls `shell.capture_event()`, and returns **without forwarding to the child** (skip-dispatch = consumption, so the scrollable never scrolls). Everything else forwards. Sign convention `y > 0 → In` follows iced's own `image_viewer`.
- the wrapper needs the **custom-widget API** (`Widget`, tree state), which 0.14 exposes only through `iced::advanced` — a feature-gated re-export that enables **no new crates** (`iced_core/advanced` and `iced_widget/advanced` are empty feature lists, verified in the locked sources). `Cargo.toml` enables the `advanced` feature on the existing `iced` dependency; "no new dependencies" still holds. Also, 0.14 has **no blanket `From<W: Widget> for Element`** — each concrete widget carries its own impl — so `ZoomWheel` needed its own `impl From<ZoomWheel> for Element`.

## Jump-to-page field: typed text in App state, pre-built `on_submit` (task 060, 2026-12-02)
- iced 0.14's `TextInput::on_submit` takes a **pre-built `Message`**, not a closure receiving the text (verified in the locked `iced_widget` 0.14.2 `text_input.rs`), and `on_input` is required for the field to be editable at all. So the typed text lives in `App` state — `jump_field: Option<String>`, `None` while the field mirrors the scroll state's `"current / total"` — and the submit message is built from the **displayed value at view-build time** (`on_submit(on_jump_submit(app.jump_field_text()))`). This is sound because every keystroke fires `on_input` first, so the view rebuilds with the current text before an Enter can land; an Enter without editing re-parses the "current / total" indicator to the current page — a no-op jump the scroll dedupe swallows.
- `on_scrolled` calls `clear_jump_field()` before any report handling, so the field re-mirrors the (new) current page on every scroll report — the task's "the field updates as the user scrolls" with **no new plumbing** (no new scroll-command or sync machinery; the submit reuses `scroll_panes_to` + the `mark_left_command` dedupe, the `on_search_step` pattern). `jump_to_page` clamps the 1-based input with `clamp(1, total) - 1` after a no-pages guard (no underflow).
- UI tests drive the field by sending `JumpField`/`JumpSubmitted` messages directly (the search-field precedent — the iced simulator does not type into inputs here), so the pre-built-`on_submit` wiring is verified by those message-driven tests plus code read, not by a simulated Enter.

## Page numbers under thumbnails: fixed text height, the chip id as highlight hook (task 061, 2026-12-02)
- the page-number line's layout height is **fixed** (`Text::height(Length::Fixed(14))` — 0.14's `layout::sized` resolves a fixed `Length` exactly, regardless of the font's line height, verified in the locked `iced_core`): the left entry height = thumbnail + 2-px gap + 14-px line is deterministic, so `pane_geometry`'s left arm counts it and the app's scroll math agrees with iced's real `content_bounds` (the UI content-height assertion pins the agreement); rendered and pending entries are the same height, so a landing render causes no layout jump (the 058 convention). `center_on` deliberately keeps the **image** height (not the entry's) — the centering convention the recenter UI test pins (`top - (viewport - 396.0) / 2`).
- iced 0.14's `Text::operate` **hardcodes `id: None`** (verified in the locked `iced_core` `text.rs`) — a `Text` cannot carry a widget id — so the current-page highlight's test hook is a **zero-padding `Container` chip** wrapping only the current number (`Container::operate` passes the id through; zero padding → the chip's layout equals the number's, no added height, no geometry drift). The simulator's `Target::Text` exposes no color/style, so the highlight is asserted by the chip's stable id plus bounds-equality with the number, not by its appearance.
