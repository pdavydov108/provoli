# Progress

## 2026-12-01 — task 041: Placeholder sizes match core's dpi quantization
- `src/main.rs` only: `page_sizes` now derives each placeholder from the render's actual size pipeline instead of the raw `round(pt * scale)` — a new `rendered_extent(doc, index, scale)` (crop∩media box via `get_page_info` → /Rotate turn → the same `round(scale * 72)` dpi quantization as `core::render::dpi_for_scale`, clamped ≥ 1 → `ceil`), backed by two small geometry helpers `render_box`/`rotated_extent` that mirror pdf_oxide's `pub(crate)` `page_render_box`/`rotated_page_extent` (not callable from provoli). The literal NIT (the dpi step) understated the divergence: the render size is crop∩media + rotate + `ceil`, not the raw media box + `round` — replicated the whole pipeline to truly "always match rendered output", all in scope (src/main.rs; `core::render` untouched).
- Omitted pdf_oxide's 16MP OOM budget (documented as a known boundary in the task Notes — it never engages at the app's fixed scales 0.5/2.0 for realistic docs; hardcoding 16MP would add a fragile third-party constant the realistic-scale tests wouldn't cover).
- Tests: 8 new — 3 `page_sizes` vs real `render_page` output (at `PAGE_SCALE`, `THUMBNAIL_SCALE`, non-integral 1.5 & 0.3, and sub-dpi 0.0001) + unit tests for `render_box`/`rotated_extent`. Confirmed the non-integral test is non-vacuous: temporarily reverting to the old `round(pt*scale)` made it fail at scale 0.3 (placeholder `(184,238)` vs render `(187,242)`); restored. 109/109 green.
- Screenshot item **pending screen unlock** (019/038/040 recurrence — session locked; capture `Screenshot_2026-12-01_11-33-25.png` shows the greeter). Layout verified from the app log instead (`pages rendered rendered=4`, no error/panic). Re-capture recipe recorded in tasks/done/041.md Notes.
- Review round 1 (APPROVE, no BLOCKING/IMPORTANT): verified the pipeline mirrors pdf_oxide line-for-line and the dpi quantization is byte-identical to `dpi_for_scale`. NIT 2 (move the size pipeline into a shared `core::render::rendered_size`) → filed as follow-up **task 053**.

## 2026-12-01 — task 040: Harden just visual/shot per 039 review NITs
- Addressed all five NITs from 039's review. `shot` now reports exactly the png its own invocation created (a `.marker` file + `find -newer`) and fails loudly if none appears — no more risk of returning a concurrently-written png. `visual` waits for the window by polling the app log for iced_winit's "Window attributes" line (aborts if the app dies, proceeds after a ~15s timeout) instead of a blind `sleep 2`; guards its kill against a stale pid file by checking `/proc/$pid/comm == provoli`; and prints only the screenshot path on success (cargo output → /tmp/opencode/visual.log, shown only on a failed build).
- Discovered `just` **echoes recipe-internal comments** to stdout (verified with a minimal justfile), so the explanatory comments were moved above the recipes — otherwise they'd have broken the "prints only the path" guarantee.
- Verified: `just visual` success path prints exactly one line (the png path); kill guard skips a live non-provoli pid and a dead pid; `shot` failure path exits 1 with a message; the wait loop actually observed the window on a real launch (window created, Vulkan adapter, no error). 101/101 green, justfile parses.
- Screenshot-content acceptance item **pending screen unlock** (019/038 recurrence — session locked, capture shows the greeter). The recipe is fully verified; only the capture content is blocked. Re-capture recipe recorded in tasks/done/040.md Notes.
- Review round 1 (APPROVE, no BLOCKING/IMPORTANT): the iced_winit log-coupling NIT is already covered by the file-level comment; the other two NITs are boundary notes on the accepted `find -newer` fix.

## 2026-12-01 — task 038: Visual loading indicator for pending pages
- Pending main-pane pages no longer read as broken/missing: the pending branch of `page_element` (src/ui/main_view.rs) renders `pending_page(height)` — Fill-width container at the reserved page height, light fill 0x2f2f2f (pane is 0x242424), centered muted "Loading…" note 0x8f8f8f/16px. Static, no new deps, style reuses `pane_style`; rendered pages and the empty pane untouched; reserved box identical to the rendered branch (no layout jump). 101/101 green.
- iced 0.14 API notes: `Container` requires its `Message` param; `center_x`/`center_y` take a `Length` argument.
- Screenshot acceptance item **pending screen unlock** (019 recurrence — session locked, captures show the greeter). Evidence: with a TEMP boot patch, the app started cleanly on a generated 1000-page PDF and was still rendering at 4s (all pages pending at the 2s capture). Re-capture recipe + `/tmp/opencode/038/big.pdf` recorded in tasks/done/038.md Notes.
- Review round 1 (APPROVE, no BLOCKING/IMPORTANT): verified against iced source that the fill draws, the explicit text color wins, sizing matches the rendered branch, all 0.14 API calls valid. NIT → filed as follow-up **task 052** (left-pane pending thumbnails are still bare `space()` — pane consistency).

## 2026-12-01 — task 037: Pin the placeholder-height invariant with a direct test
- The main-view placeholder-height invariant is now pinned at the scale that matters: `page_sizes_fixture` (src/main.rs) asserts `page_sizes(&sample_doc, PAGE_SCALE) == [(1224, 1584), (1224, 1584)]` alongside its existing `THUMBNAIL_SCALE` assertion. 792 pt × 2.0 = 1584 px is exactly what `prepare_pages` feeds the placeholders and what `render_page` produces at 144 dpi, so the layout cannot jump when a render lands. No behavior change; 101/101 green.
- The task's `page_heights` name is task-006-era — the function was generalized to `page_sizes(doc, scale)` since; extended the existing fixture test (one more scale) rather than adding a parallel test. Review round 1 (APPROVE, no BLOCKING/IMPORTANT): verified placeholder and rendered image share the same `PageState.height` and dpi is exactly 144 at `PAGE_SCALE`. NIT → filed as follow-up **task 051** (render-side pin at `PAGE_SCALE` in render.rs; currently the cross-test bridge is dpi arithmetic).

## 2026-12-01 — task 036: Single-parse startup load (load_document takes the opened document)
- `src/main.rs` only: `boot()` now delegates to a new `boot_with(path)` — the opener (logs the open error, leaves the app empty-but-usable on failure); `load_document` takes `Arc<core::open::Document>` and only does the render path (prepare_pages/thumbnails, set_document, render_pages_task) — never opens. The render-error test and the three search/mode tests open their fixture exactly once now (was twice). 101/101 green.
- Review round 1 (APPROVE, no BLOCKING/IMPORTANT): the `&Document` → `Arc<Document>` deviation was adjudicated acceptable (a borrow is infeasible — `App::set_document` and the render task both need their own `'static` handle); acceptance line amended to match. "Proves it logs `tracing::error!`" was read as "exercises the logging branch" (no subscriber in tests; capturing would need a new dev-dep, out of scope). The task's `load_page`/`load_fixture_page` names are task-005-era; the split landed on `load_document` (recorded in the task Notes).

## 2026-12-01 — task 021: Recents storage (yaml, top 5)
- `src/core/recents.rs` (new, consumed by task 022): `default_file()` (`$HOME/.config/provoli/recents.yaml`), `load(file)` (newest first; missing file/dir → empty; corrupt/unreadable → logged error, empty, no panic), `add(file, path)` (front, dedup, cap 5, parent dir created). 8 tests incl. the mandated `recents_cap`/`recents_dedup`/`recents_corrupt`; all in a temp dir, never the real `$HOME`. 101/101 green.
- Dependency: `noyalib 0.0.64` (feature `compat-serde-yaml`), logged in decisions.md. Two switches along the way: `serde_yaml_ng 0.10.0` first — this index's build pulls the C `unsafe-libyaml` binding (violates the task's pure-rust rule); then `serde_yml 0.0.13`, which review round 1 found is itself a **deprecated compat shim** over noyalib → depend on the real library (verified pure rust: `unsafe_code = "forbid"`, all-pure-rust tree).
- Review round 1 (APPROVE, no BLOCKING): besides the dependency fix, pinned non-UTF-8 path handling — serde's `Path` serializer rejects the whole list, so `add` now skips such paths up front (logged, file untouched; `recents_add_non_utf8_path_is_skipped`). NITs: `src/core/mod.rs` one-line registration + architecture.md clause logged as deviations in the task Notes; `default_file` doc notes the `HOME`-unset fallback.
- Also this session: **task 020 blocked** (`tasks/blocked/020.md`, commit `35446a1`) — iced 0.14 has no file dialog (no feature, no module; the task's "iced's file dialog is part of iced" is false for 0.14). Needs a decision: approve a new dependency (`file`/xdg-portal or `gtk4`), rescoping to a custom in-app picker, or defer. Downstream 022/023/024/025 wait on it. 036/037 (M1) are ready.
- Housekeeping: the 019 commit had absorbed the staged 020 task-start move via `git commit --amend`; split back out (`f0319e8` = 019 only, `35446a1` = the block move + notes).

## 2026-12-01 — task 019: Re-center current page on mode switch back
- `src/ui/mod.rs`: switching back from bookmarks recenters the previews on `current_page` — `center_on` computes `top − (viewport − height)/2`, pre-clamped with iced's own formula (factored `settled_offset`, bit-identical to `Scrollable`'s `Offset::absolute`), so the recenter's confirmation matches its mark exactly. `App` gains `viewport_height` (from `on_scroll`), `pending_left_scroll` (in-flight left command as `(settled offset, viewport clamped with)`) and `last_left_offset`; `mark_left_command` centralizes the mark for all three left-command sites (recenter, main-sync, search step); `prepare_thumbnails` drops a stale mark.
- **Report semantics, the crux** (verified against iced_widget 0.14.2 `notify_viewport`): iced fires `on_scroll` on ANY change of offset, bounds, or `content_bounds` beyond `f32::EPSILON` — and fires nothing while content fits the bounds. Hence the dedupe rule: a left report that **does not move the pane** is a content/bounds change (mode switch, document change, resize) — never a user scroll — and is ignored; this alone kills the recenter-resting-position desync (a toggle to bookmarks and back reports the centered offset, which names the page *above* the centered one). While a command is in flight, the moved report at the commanded offset is its confirmation (swallow); a report with a different viewport than the mark's (resize mid-flight) drops the mark and is processed normally (at worst one self-healing resync). A naive one-shot dedupe was proven insufficient by a live trace (stale content-change report before the confirmation; `tasks/done/019.md` Notes).
- Review round 1 found the not-moved-report desync and the resize race (both beyond the pre-review design); fixed in-task, pinned by `content_change_report_at_a_static_pane_is_ignored` and `viewport_change_drops_the_pending_mark`. 93/93 tests.
- Deviation (user-approved, logged in task Notes): `src/main.rs` + `src/ui/main_view.rs` carry the viewport height through `Message::Scrolled`; `src/ui/left_view.rs` closure signature.
- Screenshot **pending re-capture**: the screen was locked (greeter) for the whole session — all captures show the lock screen. Behavior verified live via a TEMP report-driven boot (trace `tasks/done/019.md` Notes: recenter settles at the exact centered offset 666 = 812 − (688 − 396)/2, panes never desync, mark cleared on confirmation); re-capture recipe recorded in the task Notes.

## 2026-12-01 — task 018: Click bookmark navigates main view
- `src/ui/left_view.rs`: `bookmark_entry` takes an `on_press: M` and wraps its row in a `MouseArea` that emits it, mirroring `thumbnail_element`'s `on_click(index)`; the `Bookmarks` branch passes `on_click(bookmark.page)` per entry (empty "No bookmarks" text stays non-clickable). `left_view` doc: `on_click` reports a clicked thumbnail's page **or** a clicked bookmark's page.
- No `mod.rs` / `main.rs` / `main_view.rs` change in the final diff: a bookmark click reuses task 009's path verbatim — `on_click(page)` → `Message::ThumbnailClicked { page }` → `on_thumbnail_click(page)` → `scroll_to(Pane::Main, top)`. Shared, not duplicated; no sync-loop risk (programmatic scrolls fire no `on_scroll`; bookmark-mode left-pane reports ignored per 017).
- Review NIT (fixed in-task): `App::view` doc in `mod.rs` also updated to name the bookmark case for consistency (in-scope file, one clause).
- Screenshot: `bookmarks.pdf` pages are blank and taller than the viewport, so a plain capture is an all-white main pane. Used a TEMP "PAGE N" badge overlay in `main_view.rs` (reverted before commit) to make the landing page unambiguous: early bookmark ("one" → page 1) → `Screenshot_2026-12-01_08-30-42.png`; late bookmark ("two" → page 2) → `Screenshot_2026-12-01_08-31-46.png`. Both show the bookmark list + main view on the clicked page. Scroll-to-page correctness proven by the shared unit-tested `on_thumbnail_click` path.
- Review: APPROVE round 1 (no blocking; 4 NITs, all fixed/recorded in-task). `just check` green at 78/78.

## 2026-12-01 — task 017: Bookmark list view
- `src/ui/mod.rs`: `App.bookmarks: Vec<core::bookmarks::Bookmark>`; `set_document` re-extracts it per document via `core::bookmarks::bookmarks(&doc)` (error → `tracing::error!` + empty list, the `set_query` pattern) and the `bookmarks()` accessor is used by `App::view`, so it is a live read path, not test-only (no dead-code allow). `panes_row` threads it; new `BOOKMARK_SPACING` (4 px).
- `src/ui/left_view.rs`: the `Bookmarks` branch renders one row per bookmark — title left, right-aligned 1-based "p. N" (core stores 0-based; display is 1-based) — or a "No bookmarks" text when empty (acceptance allows empty-or-text). Same stable-id `Scrollable` as 016, so state retention is unchanged. **Round-1 blocking fix — scroll-sync semantics:** the overflowing list made the left offset bookmark-row-meaningful in bookmark mode, so `on_scrolled` now ignores `Pane::Left` reports there, and on `Pane::Main` reports still remembers `current_page` (019 recenters on it) without commanding the left pane; doc + test `on_scrolled_in_bookmark_mode_does_not_sync`.
- Deviation — `src/core/bookmarks.rs` (015's explicit instruction "remove when 017 lands", 013 precedent): removed the five now-live `#[allow(dead_code)]`s (`Bookmark`, `BookmarksError`, `bookmarks`, `collect`, `page_of`).
- No main.rs change: bookmarks are view data, no new message or closure (click navigation is 018) — no wiring deviation this task.
- Clippy: `panes_row` hit `too_many_arguments` (8/7: 4 state slices + mode + 3 closures); scoped allow, reason "pane state slices plus one closure per interactive widget" (016 precedent on `App::view`).
- Tests (6 new, 78/78): `set_document_populates_bookmarks` (bookmarks.pdf → the 3 known (title, page) pairs, sorted), `set_document_without_bookmarks_holds_an_empty_list` (sample.pdf → empty, no panic), `view_builds_layout_in_bookmark_mode_with_bookmarks`, `on_scrolled_in_bookmark_mode_does_not_sync` (round-1 blocking fix); left_view `left_view_in_bookmark_mode_with_entries` / `_without_entries` (replacing 016's placeholder test).
- Review NIT filed as 050: `set_document`'s extraction-`Err` branch (log + empty list) untested — needs a fixture whose outline pdf_oxide cannot read (048's constraint).
- Screenshot `Screenshot_2026-12-01_07-39-05.png`: TEMP boot patch (loaded `bookmarks.pdf` + toggled to bookmark mode; reverted, re-checked green) — 3 entries sorted by page with right-aligned page numbers, "Pages" button in the menu bar; the main-pane dark band is the same pre-existing window-size artifact as 016.

## 2026-12-01 — task 016: Left view mode toggle
- `src/ui/mod.rs`: `pub enum LeftMode { Pages (default), Bookmarks }`; `App.left_mode` + `left_mode()` / `toggle_left_mode()`; `App::view` gains a trailing `on_left_mode_toggle` closure and threads the mode through `panes_row` → `left_view`. The 8 closure params tripped clippy `too_many_arguments` under `-D warnings`; answered with a scoped `#[allow(…, reason = "one closure per interactive widget")]` — one closure per interactive widget is the crate's wiring idiom, and a param struct would hide it.
- `src/ui/left_view.rs`: `left_view(mode, …)` keeps ONE `Scrollable` with the stable `Pane::Left.id()` in both modes; only its content swaps (thumbnails column ↔ `space()` placeholder for 017). **Scroll-position preservation is by mechanism, verified in the pinned registry source** (iced_widget 0.14.2 `scrollable`: offset stored unclamped, clamped at render via `Offset::absolute`; iced_core 0.14.0 `Tree::diff` retains widget state by type tag at equal tree positions). The `left_view` doc states the invariant; an interactive unit test needs `iced_tester` (new dev-dep, forbidden) — reachable at M4 (task 023).
- `src/ui/menu_bar.rs`: toggle button in BOTH bar rows (closed- and open-search), always visible; label is the mode a press switches TO ("Bookmarks" in pages mode, "Pages" in bookmark mode) via `mode_button_text`. New `on_mode_toggle` closure param, first in the param list.
- Deviation — `src/main.rs` (006–012 wiring precedent, logged in task Notes, flagged to user): `Message::LeftModeToggled` + `update` arm (`app.toggle_left_mode()`), `view()` closure, and the variant in the two exhaustive test-helper `match` arms.
- Tests (5 new, 73/73): `left_mode_defaults_to_pages`, `toggle_left_mode_flips_between_modes`, `view_builds_layout_in_bookmark_mode`, `left_view_in_bookmark_mode`, `update_left_mode_toggle_flips_mode`; the existing left_view tests and all `app.view(...)` test call sites updated to the new signatures.
- Screenshots (`/tmp/opencode/shots`): `Screenshot_2026-12-01_07-13-50.png` = acceptance shot in bookmark mode (TEMP boot patch `toggle_left_mode()` after `load_document`; menu bar shows "Pages", left pane empty; patch reverted, re-checked green); `Screenshot_2026-12-01_07-16-50.png` = default boot (thumbnails + "Bookmarks" button — startup default confirmed); `Screenshot_2026-12-01_07-16-09.png` = baseline via git stash of the original code — main-pane page top at the identical pixel row (1058) in all three, so the dark band above the page is a pre-existing compositor/window-size artifact, not a 016 regression.

## 2026-11-30 — task 015: Core bookmark extraction
- `src/core/bookmarks.rs`: `bookmarks(doc) -> Result<Vec<Bookmark>, BookmarksError>` — flat (title, page) list from pdf_oxide's outline, sorted by page index (stable: same-page items keep outline order). `PdfDocument::get_outline()` → depth-first `collect` (item, then children) → `page_of` resolves `Destination::PageIndex` directly and `Named` via `resolve_named_destination`; unresolvable items are skipped (no error); `Ok(None)` (no `/Outlines`) → empty list. `BookmarksError` follows the search.rs wrap pattern (inner pdf_oxide error, From, Display, source).
- New fixture `tests/fixtures/bookmarks.pdf` (hand-written minimal PDF, real xref, offsets via throwaway Python): 2 empty pages 612×792; outline lists "Provoli bookmark: two" (page 2) FIRST, then "one" (page 1) with nested child "intro" (page 1) — one fixture proves sorting, flattening, and stable order. `sample.pdf` (no outlines) covers the empty-list case.
- pdf_oxide 0.3.78 API (registry `src/outline.rs`): `get_outline() -> Result<Option<Vec<OutlineItem>>>`; `OutlineItem { title, dest: Option<Destination>, children }`; titles via the shared text-string decoder (UTF-16BE BOM / PDFDocEncoding); `/Dest [pageRef /XYZ …]` → `PageIndex` via a single `all_page_refs` walk; `/A`→`/D` action dests and named-dest trees also handled upstream.
- Dead-code convention: five items (`Bookmark`, `BookmarksError`, `bookmarks`, `collect`, `page_of`) carry `#[allow(dead_code, reason = "consumed by task 017 (bookmark list view)")]` — allow, not expect, per decisions.md. Remove when 017 lands.
- Deviation (one line, logged): `pub mod bookmarks;` in core/mod.rs; architecture.md already names the module.
- Tests (3, +68/68): `bookmark_list` (exact flat list), `bookmark_none` (empty, not Err), `bookmark_sorted` (pairwise non-decreasing). No UI change → no screenshot.
- Review round 1 APPROVE, no blocking; NITs filed as 048 (tracing log on the skip path + a skip-path test; the fixture would need an xref regen, deferred together).

## 2026-11-30 — task 014: Closing search clears highlights
- Mostly already true from 011/013: closing the search (`toggle` → `SearchState::close`) clears query/matches/position, and `main_view` draws highlights solely from `search.matches()`, so closing already left zero highlights; `menu_bar.rs` and `main_view.rs` needed no change.
- The one real gap: `App::set_document` swapped the document without touching the search, so an active search kept matches from the previous document. It now resets the search to `SearchState::default()` (full reset, field closed — reuses the `close()` semantics, one line, avoids carrying the old query into a new document; at boot `load_document` builds a fresh App so the reset is a no-op there). Documented in the `///` doc, the Plan, and the Notes.
- Tests (2, +65/65): `reopening_search_with_same_query_reruns_search` (open → query → (1,2) → close → re-open with empty field → same query → (1,2) + 2 matches again) and `set_document_resets_search_state` (active search with 2 matches → second document instance → closed, no query, no matches, no position); the latter fails against the pre-fix code.
- Screenshot `Screenshot_2026-11-30_22-12-48.png`: TEMP boot patch opened the search with "Provoli fixture", then a delayed `SearchToggled` (`Task::stream` + `stream::once` + 1 s `std::thread::sleep` — the only delay available without a new dependency) closed it before the shot; reverted, re-checked green. Pixel scan: 0 opaque- and 0 translucent-yellow pixels in the app region; menu-bar crop shows the closed "Search" button with page 1's matching text unhighlighted.
- Review round 1 APPROVE, no blocking; NIT filed as 047 (extract a `fixture_path()` helper in the ui tests module — the `concat!` fixture-path block is now triplicated).

## 2026-11-30 — task 013: Yellow highlights on search results
- Every active-search match is highlighted in translucent yellow on its page in the main view only: `src/ui/main_view.rs` overlays a iced `Canvas` (`HighlightProgram`, `State = ()`) on each rendered page that has matches, via `Stack` (image first = base layer). `page_highlights(matches, page, height_px, scale)` is a pure PDF→page-pixel conversion (per-page filter; `x = rect.x*scale`, `y = height_px - (rect.y + rect.height)*scale`, scaled w/h) — fixture (72,720,w,h=12) @ scale 2.0, page 1584px → (144,120,258.8,24).
- `ui/mod.rs`: `PAGE_SCALE` moved from `main.rs` to here (`pub(crate)`); `SearchState::matches() -> &[Match]` accessor; `App::view` threads `search.matches()` through `panes_row` to `main_view`. `PageState` gains `width` and `prepare_pages` takes `&[(u32,u32)]` pixel sizes (mirrors `prepare_thumbnails`) so the program knows the page's real pixel aspect as data.
- **Key iced 0.14 quirk (the main bug):** the Canvas widget draws program geometry inside `renderer.with_translation(Vector::new(bounds.x, bounds.y), …)`, so geometry is **canvas-local** (0,0 = canvas top-left). The centered contain-fit origin must be computed from `bounds.size()`, not `bounds.center_*()` (window coords) — the latter pushed highlights thousands of px off-screen (first screenshot showed nothing). `Image`'s default `ContentFit::Contain` + centering is reproduced exactly.
- **Deviation — `Cargo.toml` (the "no new dependencies" line):** enabled iced's `canvas` feature — a feature of the existing dep, no new top-level crate, but it adds 6 previously-absent transitive crates (`lyon`, `lyon_algorithms`, `lyon_geom`, `lyon_path`, `lyon_tessellation`, `float_next_after`), all pure rust. There is no non-canvas way to draw pixel-exact rectangles over an image in iced 0.14 (no rectangle widget, no absolute positioning, `Overlay` is menu-only). Logged in `decisions.md` (hard rule) — reviewer-approved.
- **Design choice:** translucent yellow (`from_rgba(1,1,0,0.5)`) so the matched text stays legible (standard search-highlight UX). `page_element` builds the page `Image` once and overlays the Canvas only when that page's highlights are non-empty.
- `search.rs` (logged deviation): removed `Match.rect`'s `#[allow(dead_code)]` (now consumed). `main.rs` (logged deviation): uses `ui::PAGE_SCALE`, `prepare_pages(&page_sizes(&doc, PAGE_SCALE))`, dropped the redundant `page_heights`.
- Tests: `page_highlights` (fixture flip+scale, per-page filter, empty); `main_view_with_rendered_page_and_match` (canvas path); direct `matches()` assertions in three search tests (populate → len 2; empty-query & closed → empty).
- Verified: `just check` green 63/63 (3 new test fns); live screenshot `Screenshot_2026-11-30_21-58-02.png` (TEMP boot patch opened search + "Provoli fixture", reverted, re-checked) — main pane shows the yellow highlight on the matched line, thumbnail pane shows none; confirmed via pixel-scan + magnified crop (the compositor restored the old window size so the TEMP `window_size` didn't take effect).
- 037 is now stale (it tests the deleted `page_heights`); noted in the task for re-targeting to `page_sizes(&doc, PAGE_SCALE) == [(1224,1584),(1224,1584)]`.
- Review: round 1 CHANGES_REQUIRED (1 blocking — `canvas` feature not logged in decisions.md — + 4 NITs), all fixed; round 2 APPROVE, no blocking, no remaining NITs.

## 2026-11-30 — task 012: Iterate through search results
- "‹"/"›" buttons in the open search bar step through the matches with wrap-around: `SearchState::step(next)` (`(c+1) % n` / `n-1` from first, no-op with zero matches); `App::on_search_step(next) -> Option<(f32, f32)>` steps and returns the containing page's top offset in BOTH panes via the existing `page_tops(pane)` (009 only scrolled the other pane), setting `current_page` so 008's scroll-sync dedupe continues from the jumped page. `main.rs` (user-approved deviation, 006–011 precedent): `Message::SearchStep { step: ui::SearchStep }`, arm returns `Task::batch` of two `scroll_to`s — programmatic scrolls never fire `on_scroll` (008 fact), so no sync loop. New `pub enum SearchStep { Previous, Next }` in `ui/mod.rs`.
- Indicator now reads "i of n results" via `SearchState::current_position() -> Option<(usize, usize)>` (the optional count display the task allowed); 011's `result_count()` was consumed only by the indicator/tests, so it was removed and 011's tests re-expressed in terms of `current_position`.
- Removed the now-consumed 011 `#[allow(dead_code)]`s: `SearchState::current`, `current_match`, and `Match.page` (the `search.rs` edit is a logged deviation; `Match.rect` keeps its allow for 013).
- Tests: `step` is driven on `SearchState` directly (the public API hands out `&App` whose `search()` is shared, so `&mut` step isn't reachable through it) — wrap-around both ends, single-result stays, zero-result no-op; App-level `on_search_step` asserts the pane offsets (`1224+PAGE_SPACING` / `396+THUMBNAIL_SPACING`) and the dedupe hand-off; 2 update-arm tests in `main.rs`.
- clippy `-D warnings` rejected the `let-else` in `on_search_step` (`question_mark`) — the `?` form is the accepted one.
- Verified: `just check` green 60/60 (7 new tests) twice (before/after reverting the TEMP screenshot patch); live screenshot `Screenshot_2026-11-30_21-38-32.png` — after one next-press the indicator reads "2 of 2 results" and the main pane is on page 2; the left pane's commanded scroll clamps to 0 in a tall window (same as the 008/009 screenshots, recorded there).
- Review APPROVE, no blocking; NITs filed as 046 (extract the third `scroll_to` copy in `update` into a helper — same dup as 043, `update` now past the ~50-line soft line; `on_search_step` doc omits the third `None` case: result's page has no prepared top).

## 2026-11-30 — task 011: Search field in top menu
- Typing in the top-bar search field now runs the 010 core search and shows a result indicator ("no results" / "N results"); the bar toggles between a "Search" button (closed) and field + indicator + "×" (open). New `src/ui/menu_bar.rs` replaces the placeholder `menu_bar` in `ui/mod.rs` (owns `MENU_BAR_HEIGHT`/`BAR_COLOR`); `SearchState { open, query, matches, current }` in `ui/mod.rs` — closing discards query/matches (a closed search holds no results), `current` stays 0 (task 012 iterates it).
- `PdfDocument` is not `Clone` (verified in registry source), so `App` keeps `document: Option<Arc<core::open::Document>>`; `main.rs` (user-approved deviation, 006–010 precedent) wraps the opened document in an `Arc`, shares one clone to the app, and hands the other to `render_pages_task`. New messages `SearchToggled`/`QueryChanged`; the toggle arm commands `iced::widget::operation::focus(ui::search_field_id())` on open (same operation pattern as `scroll_to`).
- 010's module-level `#![expect(dead_code)]` in `search.rs` became item-level `#[allow(dead_code, reason = …)]` on `Match.page` (012) and `Match.rect` (013) — under `cargo clippy --all-targets` an item-level `expect` is unfulfilled in the test target (tests use the items) while dead_code fires in the non-test target; `allow` with `reason` is the only honest fit. Same treatment for `SearchState::current`/`current_match`.
- iced 0.14 quirks (registry source): `Row` vertical alignment is `align_y` (no `align_items`); the focus command is `iced::widget::operation::focus` (sibling of `scroll_to`), not a `focusable` module; zero-arg callback closures write `|| ()` in tests.
- Verified: `just check` green 53/53 (8 new tests: 6 search-state in `ui`, 1 update-arm in `main`, 1 view-with-search-open); live screenshot `Screenshot_2026-11-30_21-30-00.png` (TEMP boot patch pre-filling "Provoli fixture", reverted, `just check` re-run green) — field + "2 results" indicator + close button in the top bar.
- Review APPROVE, no blocking; NITs filed as 045 (direct test for `search_field_id`, `set_query` assigns `self.query` before the early returns so "closed ⇒ no query" isn't airtight for 012/013).

## 2026-11-30 — task 010: Core text search API
- `src/core/search.rs` (new module, pre-cleared by architecture.md's module layout): `search(doc, query) -> Result<Vec<Match>, SearchError>` — plain case-sensitive substring match via pdf_oxide's `TextSearcher::search` with `SearchOptions::new().with_literal(true)` (literal = regex-escaped substring). `Match { page, rect }`: 0-based page index plus the match's bounding box.
- Key pdf_oxide 0.3.78 facts (registry source): the `search` module is unconditional (no cargo feature gate; `regex` is a plain dependency) — no new dependency needed. `Match.rect` reuses pdf_oxide's `geometry::Rect`; it is in PDF coordinates (points, page origin bottom-left) and has **span-level granularity** — `compute_match_bbox` uses the whole containing span's box, so identical queries on the "page one"/"page two" fixture pages differ in width. Measured: x=72.0, y=720.0 (the `Td` position), height=12.0 (font size), width 129.4/128.1 per page. The UI will need a y-flip against page height to place matches on the rendered image.
- Empty query short-circuits to `Ok(empty)` (an empty regex would yield meaningless zero-width matches per page); a miss returns `Ok(empty)`, `Err` only on extraction failure. `SearchError` mirrors `OpenError`/`RenderError` including `source()`.
- clippy `-D warnings` dead-code on the binary crate: module-level `#![expect(dead_code, reason = ...)]` — self-cleaning, it errors out once the later search-UI task consumes the API, forcing removal then.
- `src/core/mod.rs` one-line `pub mod search;` — user-approved scope deviation (006–009 precedent).
- Verified: `just check` green 45/45 (5 new tests: `search_hit`, `search_miss`, `search_is_case_sensitive`, `search_matches_substring`, `search_empty_query_returns_empty_list`); test names `search_hit`/`search_miss` match the task's acceptance wording. Fixture ground truth taken from the PDF's raw content streams. No UI change, so no screenshot (rules.md step 5 applies to UI tasks only).
- Review APPROVE, no blocking; NITs filed as 044 (span-level bbox docs/comments, `SearchError::source()` test, fixture-path helper dedupe — the fourth copy; task 029 deferred it to this task, and a conscious decision on the mixed pdf_oxide-type convention in the core API).

## 2026-11-30 — task 009: Click thumbnail navigates main view
- Clicking a page thumbnail now scrolls the main pane to that page's top: each thumbnail in `left_view` (rendered image or pending placeholder) is wrapped in a `MouseArea` emitting `on_click(index)` on press; `App::on_thumbnail_click(page) -> Option<(Pane, f32)>` returns the main pane's page-top offset and sets `current_page`, so 008's scroll-sync dedupe continues from the clicked page (a later scroll report on the same page is a no-op).
- `main.rs` (user-approved scope deviation, 006–008 precedent): `Message::ThumbnailClicked { page }` with the same `scroll_to(Pane::id, AbsoluteOffset)` update arm as `Scrolled`, third `view` closure, test adaptations.
- iced 0.14 quirks (verified in registry source): `MouseArea` is exported at the `iced::widget` root only (its module is private); `on_press` takes a pre-built message value; the `MouseArea -> Element` conversion requires `Message: Clone`, so `M: Clone` propagates up `left_view` → `panes_row` → `App::view` and the real `Message` now derives Clone. `MouseArea` only captures wheel events when it has its own `on_scroll`, so pane scrolling over thumbnails is unaffected.
- Verified: `just check` green 40/40 (5 new tests); live screenshot `Screenshot_2026-11-30_20-35-20.png` (temporary boot patch simulating the click on thumbnail 2, reverted afterwards, `just check` re-run green) — main pane on page 2, pixel-measured flush at the page-2 slot top (offset 1594); left pane unchanged with the clicked thumbnail in view.
- Review APPROVE, no blocking; NITs filed as 043 (pointer-cursor hover affordance, duplicate `scroll_to` lines in the two update arms).

## 2026-11-30 — task 008: Synchronized scrolling
- Page-level pane sync: `App::current_page` + `on_scrolled(pane, offset) -> Option<(Pane, f32)>` in `src/ui/mod.rs`; each pane's `Scrollable` gets a stable `Id` (`Pane::id`) and an `on_scroll` reporting `absolute_offset().y`; `Message::Scrolled` → `iced::widget::operation::scroll_to(Pane::id, AbsoluteOffset)` (user-approved `main.rs` deviation, 006/007 precedent). `PAGE_SPACING`/`THUMBNAIL_SPACING` moved to `ui/mod.rs`, shared by layout and offset math; `page_at_offset` uses a 1 px tolerance so clamped commanded scrolls still name the same page.
- iced 0.14 constraints (verified in registry source): `Scrollable::on_scroll` requires an owned `impl Fn(Viewport) -> M + 'a` → `App::view` takes one callback per pane; a programmatic `scroll_to` does NOT fire the target's `on_scroll` (only user input does) → the feedback loop is impossible by construction, `current_page` dedupe is the second line of defense; `notify_viewport` skips non-overflowing panes entirely.
- Verified: `just check` green 35/35; live screenshot `Screenshot_2026-11-30_20-17-55.png` (temporary boot patch simulating a left-pane scroll to its page-2 top, reverted afterwards, `just check` re-run green) — main pane on page 2, left pane's page-2 thumbnail in view. Simulated left→main instead of main→left: with the fixture, the left pane's 802 px content never overflows a tall window's viewport, so a commanded left scroll clamps to 0 (recorded in task Notes).
- Review APPROVE, no blocking; NITs filed as 042 (loosen `M: 'static` on `App::view`/`menu_bar`, test for `Pane::id`, fix 008 Notes clamp phrasing).

## 2026-11-30 — task 007: Left view: page thumbnails
- Left pane now shows a scrollable list of page thumbnails, one per page in document order, rendered in the background via `core::render_page` at `THUMBNAIL_SCALE` (0.5 → 306×396 px for the fixture); pending thumbnails are `space()` placeholders at exact pixel size (no layout jump).
- `ui/mod.rs`: `ThumbnailState { width, height, image }` + `prepare_thumbnails`/`complete_thumbnail` on `App`; placeholder `left_pane()` replaced by the real `left_view`. New `src/ui/left_view.rs` mirrors `main_view`'s pattern.
- `main.rs` (user-approved scope deviation, logged in task Notes): `ThumbnailRendered` message; render loop emits a page AND a thumbnail per page; `page_sizes(doc, scale)` is the shared source for placeholder sizes, `page_heights` wraps it.
- Verified: `just check` green 25/25; `just visual` screenshot `Screenshot_2026-11-30_19-24-32.png` shows both thumbnails in order in the left pane. First task verified with the new `just visual` flow.
- Review APPROVE, no blocking; dpi-quantization consistency NIT filed as 041 (placeholder `round(pt*scale)` vs core's `round(scale*72)` dpi agree at current scales only).

## 2026-11-30 — task 039: Screenshot-based visual verification for UI tasks
- `justfile`: `shot` (cosmic-screenshot non-interactive via xdg portal, prints newest file from /tmp/opencode/shots) and `visual` (build → launch → sleep 2 → shot → kill). Replaced the user's grim draft per the 2026-11-30 decision (portal verified working on Niri; grim is the documented fallback).
- `visual` pid fix: each just recipe line runs in its own shell, so the draft's `pid=$!`…`kill $pid` never killed the app — pid now written to /tmp/opencode/provoli.pid. App output silenced (tracing writes to stdout, not stderr).
- rules.md §Workflow step 5 (UI tasks: run `just visual`, read the screenshot, record file name in Notes) and TEMPLATE.md screenshot acceptance line kept from the user's draft; double blank line tidied.
- Verified: `just visual` prints only the screenshot path; screenshot `Screenshot_2026-11-30_18-54-01.png` shows the app's main view ("Provoli fixture: page one"); app confirmed killed after every run. `just check` green, 18/18.
- Note: `git mv` (task-start) needs the new task file staged first.

## 2026-11-30 — task 006: Main view: scrollable all pages
- Main pane now shows every page as a continuous vertical `Scrollable` column; `App` holds `Vec<PageState>` (`height` + optional rendered `Handle`); pending pages are `space()` placeholders at the exact pixel size (no layout jump).
- `main.rs` switched to closure-based `iced::application(boot, update, view)` (user-approved scope deviation): boot opens the fixture, prepares slots, and returns `Task::stream` that renders all pages on a background worker, one `PageRendered` message per page; `update` stores via `complete_page`. App still does not hold the `Document` (task 013).
- Verified: 18 tests green (order, all-fail, out-of-range, update store); launch + cosmic-screenshot on sample.pdf and a scratch 20-page PDF (temp boot patch, reverted) — 20 pages in 221ms on the worker, boot frame never blocked.
- Review APPROVE, no blocking; NITs filed as 037 (pin `page_heights` = 1584px at scale 2.0 with a test) and 038 (visual loading indicator for pending pages).
- Note for task 036: `load_page` no longer exists — 006's `load_document(&Path)` already opens once at boot; reconcile 036's wording when it starts.

## 2026-11-30 — task 035: Descriptive open failure in the render-error test
- `load_page_render_error_keeps_app_usable` returns `Result<(), OpenError>` and `?`s the first open — an open failure now fails with the descriptive error instead of a bare assert. (The NIT's "parsed once" framing was wrong: `load_page`'s `&Path` signature re-opens; true single-parse fix = task 036.)
- `just check` green, 12/12.

## 2026-11-30 — task 034: Clarify when the Done summary is written
- rules.md §Workflow step 5 now states the "Done summary" is written after the `/wrap` review approves (first flagged in task 031's review; 032/033 already followed it).
- Docs-only; `just check` green, 12/12.

## 2026-11-30 — task 033: Prove render-error branch taken + real xref in fixture
- `App::has_page()` (cfg(test) for now — clippy: unused in non-test builds) + test `has_page_tracks_state`; the render-error test now asserts `!app.has_page()`.
- `render-error.pdf` regenerated with a correct xref table; behavior unchanged. `just check` green, 12/12.

## 2026-11-30 — task 032: Note the NAN clamp in render_page's doc
- `render_page`'s degenerate-input note now covers `f32::NAN` clamping to 1 dpi (`f32::max` returns the non-NaN operand).
- Doc-only; `just check` green, 11/11.

## 2026-11-30 — task 031: Stronger source() assertion + 028 wording fix
- `open_error_exposes_source` downcasts the source to `pdf_oxide::error::Error` (type-level proof, the NIT's suggested alternative).
- 028's Notes record that cleanup-on-panic for the temp file was deliberately de-scoped. `just check` green, 11/11.

## 2026-11-30 — task 030: Cover render-error path + document PANE_COLOR
- New fixture `tests/fixtures/render-error.pdf`: zero-size MediaBox opens fine but fails pdf_oxide rendering (probed: missing box/contents and dangling fonts do NOT fail).
- `src/main.rs`: test `load_page_render_error_keeps_app_usable`; `fixture_path` now takes a name and returns an owned PathBuf.
- `PANE_COLOR` documented. `just check` green, 11/11.

## 2026-11-30 — task 029: Document render_page scale quantization
- `render_page` doc now states scale quantizes to nearest integer dpi (scale × 72) and clamps to 1 dpi for scales that round to ≤ 0.
- Doc-only; `just check` green, 10/10. fixture_path dedup NIT stays deferred to the task that adds a third core test module.

## 2026-11-30 — task 028: Harden core open error and test hygiene
- `OpenError::source()` returns the wrapped pdf_oxide error; new test `open_error_exposes_source`.
- `open_bad_path` temp file now `provoli-corrupt-{pid}.pdf` (no cross-process collisions).
- 003.md Notes corrected (main.rs exception = 2 lines). `just check` green, 10/10.

## 2026-11-30 — task 026: Robust startup log level
- `src/main.rs`: subscriber now uses explicit `with_max_level(tracing::Level::INFO)` (NIT from task 001's review). Verified live: INFO startup line still on stdout. `just check` green.

## 2026-11-30 — task 027: Rescope NIT tasks after 002
- 026.md rewritten: only the `src/main.rs` tracing-level fix remains (stale view-test requirement dropped, supersession by 002→023 noted in Context).
- 023.md gained an acceptance line: upgrade `view_builds_layout` to a real tree assertion once the `tester` feature lands.
- Bookkeeping only; `just check` green.

## 2026-11-30 — task 005: Main view shows first page
- `App { page: Option<Handle> }` + `set_page`; new `src/ui/main_view.rs` (page image or empty placeholder).
- `main.rs`: `fn boot()` opens the fixture and renders page 0 (scale 2.0); core errors → `tracing::error!`, app still shows.
- iced `image` feature enabled (non-default; user-approved, decisions.md). 0.14: boot must be `Fn`; `Image::new` needs a type annotation.
- Premultiplied RGBA passed straight to `Handle::from_rgba` (fine while backgrounds are opaque — noted in task Notes).

## 2026-11-30 — task 004: Core render page to RGBA buffer
- `src/core/render.rs`: `PageImage`/`RenderError`/`render_page(&Document, page_index, scale)` over pdf_oxide `rendering::render_page` with `RawRgba8`.
- Enabled pdf_oxide `rendering` feature (non-default; +5 pure-rust transitive crates) — user-approved, logged in decisions.md.
- API gotchas: `RenderOptions` not constructible via struct literal (`pub(crate) scale_override`) → `with_dpi().as_raw()`; scale quantized to integer dpi.
- `pub(crate) Document::pdf()` accessor added to open.rs (approved). `just check` green, 5/5 tests.

## 2026-11-30 — task 003: Core open PDF
- `src/core/open.rs`: `Document`/`open_document`/`OpenError` over `PdfDocument::open`; 2-page fixture `tests/fixtures/sample.pdf` (text lines for later search tasks).
- `mod core;` in main.rs behind `#[allow(dead_code)]` until task 005 uses it; architecture.md gained a Module layout section (both user-approved scope exceptions).
- pdf_oxide 0.3.78 API: `PdfDocument::open`, `page_count() -> Result<usize>`; its Error already wraps io errors.

## 2026-11-30 — task 002: Split layout (menu bar + panes)
- `src/ui/mod.rs`: `App` state + `view()` — menu bar on top, left/main panes 1:3 (`FillPortion`), placeholder backgrounds via `container::Style`.
- `src/main.rs` now only wires the iced app.
- 0.14 API gotchas logged in task Notes (no `Percentage`, no `container()` fn, no widget `.background()`, `Element` has no default Theme/Renderer).
- View tree test deferred to task 023 (`tester` feature); smoke test added for now.

## 2026-11-30 — task 001: Scaffold iced app
- Replaced hello-world with `iced::application(|| (), (), view).title("Provoli")`, empty `Column` frame.
- Added `tracing-subscriber` (user-approved scope exception; logged in decisions.md).
- Verified live: window attributes `title: "Provoli"`, `INFO provoli: provoli started` on stdout, `just check` green.
- Note: 0.14 uses the builder API (`iced::application(boot, update, view)`), not the old `Application` trait.
- Note: `cargo build` needed separately — `just check` does not build the executable.
