# Big picture
This app should be able to:
- display any conforming PDF
- have a UI similar to evince
- narrow view on the left shows page previews by default
- main view in the middle shows PDF pages
- left and main view scrolls simultaneously
- it is possible to search text within PDF
- it is possible to iterate through search results
- search results are highlighted with yellow (only in the main view)
- when user closes the search, all highlights disappear
- if user jumps to the search result, both views are scrolled to the page containing result
- left view can be switched to bookmarks mode
- in bookmarks mode left menu no longer shows page previews, but instead shows a list of bookmarks sorted by page of the bookmark
- if user clicks a bookmark list entry, main view moves to the bookmark page
- if user switches left view to page preview mode, the current page (the one in the main view) should be in the middle of left view
- there is an option in the top menu to open a new file
- there is an option in the top menu for recent files, with top 5 recents
- recent files list is stored in $HOME/.config/provoli/recents.yaml, only 5 last elements are stored
- UI should be covered by iced tests

## Milestones

- **M1 — Core viewer**: open a PDF, render pages in the main view, page previews in the left view, synchronized scrolling. (tasks 001–009)
- **M2 — Search**: search text, iterate results, yellow highlights in the main view, jump-to-result scrolls both views, closing search clears highlights. (tasks 010–014)
- **M3 — Bookmarks**: left-view mode switch, bookmark list sorted by page, click navigates, re-center current page when switching back. (tasks 015–019)
- **M4 — App shell**: top menu (open file, recents), recents persisted to `$HOME/.config/provoli/recents.yaml`, UI covered by iced tests. (tasks 020–025)

## V2 — a reader that scales (planned 2026-12-02)

V2 makes provoli comfortable with large documents and adds the everyday
navigation a PDF reader needs: zoom, jump-to-page, the user's own bookmarks,
and a cleaner app shell. Search highlights keep the M2 rule — closing the
search clears them. One rename vs V1: the PDF's outline (what V1's
"bookmarks mode" showed) becomes the read-only *Outline* mode; *Bookmarks*
means the user's own list.

- **M5 — Large documents**: opening a big PDF no longer freezes the app; pages render on demand as the viewports scroll (viewport-driven rendering), off-screen images are evicted to bound memory, and the user can see what is still loading. (tasks 056–058)
- **M6 — Navigation and zoom**: zoom in the main view only (buttons + Ctrl+wheel; the left view never zooms), a jump-to-page field ("current / total", upper right), page numbers under every thumbnail, window size/position plus per-document layout (left pane width, zoom) persisted in `$HOME/.config/provoli/`, and a left pane that is narrower by default and user-resizable. (tasks 059–064)
- **M7 — App shell**: "open file" and the recents grouped into a top-left three-dots dropdown menu, a document-properties popup, and the search "N of M" counter moved to an overlay on the main pane. (tasks 065–067)
- **M8 — Bookmarks and search**: the left pane gets three modes — Pages, Bookmarks (the user's own, per document: add the current page, remove, stored in `$HOME/.config/provoli/`), and Outline (the PDF's read-only outline) — switched by icon tabs at the top of the pane; search gains a case-sensitivity toggle. (tasks 068–071)
- **M9 — COSMIC-native platform**: provoli runs on libcosmic — the real COSMIC theme (system v1 files, spacing density, theme font) and the native menu; the top row becomes the COSMIC header bar (File menu left, search and jump field right). (tasks 101–103, branch `cosmic-native`)
- **M10 — Grooming: a clean architecture** (branch `cosmic-native`): a maintainability pass after the platform swap. The codebase no longer carries the pre-swap era: no vestigial indirections (the `theme.rs` spacing wrapper, the `text()` re-export), no dead code or stale `#[allow(dead_code)]`s, no visibility wider than the crate needs, no comments citing vanilla-iced quirks that no longer hold; bookmark rows rename through the fork's native double-click (the hand-timing is deleted); `ui/mod.rs` is split into state and view; the docs (architecture.md, module docs) match reality; and the one styling decision the swap surfaced without one (the accent-colored add-bookmark button) is resolved neutral. The hand-rolled gray palette stays as design.md codifies it (user decision, 2026-12-06). (tasks 119–125)
- **M11 — COSMIC frost** (branch `cosmic-native`): the window frosts like every other COSMIC app. Task 126 restores the missing `wayland` feature so libcosmic's frost mechanism (compositor `ext-background-effect-v1` blur request, `theme.transparent`) is compiled in — the header bar and the window background around the pages go translucent at the theme's frost alpha, the PDF pages stay opaque. Task 127 makes the hand-rolled gray surfaces (left pane, properties panel, search counter chip, ⋮ dropdown, mode tabs) participate in the frost — same hues, drawn at the frost alpha when frost is on — completing "frost on the surfaces, except the main-view pages". (tasks 126–127)
- **M12 — Left pane toggle** (branch `cosmic-native`): a button in the header bar hides and shows the left pane — hidden, the main pane takes the full width; the left mode and position survive the hide and are re-commanded on show. (tasks 128–129)
- **M13 — Hotkeys** (branch `cosmic-native`): evince-style keyboard shortcuts on top of one app-level key-capture mechanism (130) that stays silent while a header text field is focused: page navigation (Page Up/Down, Ctrl+Home/End — 131), zoom (Ctrl+= / Ctrl+- / Ctrl+0 — 132), and the actions (Ctrl+F search, Ctrl+L jump-to-page, Ctrl+O open, F9 left-pane toggle — 133). (tasks 130–133)
- **M14 — Menu and windows** (branch `cosmic-native`): a "View" dropdown next to "File" carrying the zoom rows moved out of the File menu (134); the dropdown rows show their hotkeys right-aligned, COSMIC Files' way, via the menu bar's own `key_binds` map (135); multi-window support — each window owns its app state, a new empty window can open, closing a window frees its state, closing the main window exits (136) — and the File menu's "New window" row (Ctrl+Shift+N, evince's binding) opens one (137). (tasks 134–137)
- **M15 — Desktop integration** (branch `cosmic-native`): the desktop entry declares `application/pdf` (`MimeType`), so provoli appears in the file manager's "Open with" for PDFs — COSMIC Files reads the field directly, no install-time hook. (tasks 148)
- **M16 — Architecture grooming** (branch `cosmic-native`): the follow-up to M10's grooming pass, filed from the 2026-12-09 architecture analysis: the three YAML persistence stores share one core mechanism (149), the pass-through `ui::App::view` layer folds into `panes_row` (150), and a cleanup batch — the store-path helper, the properties popup's `unwrap`, the `ui` re-export visibility audit, the `tests/ui` split, and the architecture.md drift (151). (tasks 149–151)
- **M17 — About** (branch `cosmic-native`): the header's menus gain a third root — Help — carrying "About provoli…": an overlay panel (the properties-popup pattern) listing the app's build facts — version, git branch, commit, build profile — captured at compile time by a new `build.rs`. (task 153)
- **M18 — README** (branch `cosmic-native`): the repo's front door: a rewritten README.md — what provoli is, a window-only screenshot of the app with a document open, build/run/install incl. the .deb, the shortcuts, the development recipes. (task 154)
- **M19 — Move-safe stores** (branch `cosmic-native`): the stores' entries carry a content fingerprint — size, first/last 64 KiB, page count — as the document's identity, so relocating or renaming no longer orphans them: a path miss falls back to a fingerprint scan and re-keys the entry; bookmarks re-key on open (task 155), recents re-key on record (task 156), and pre-fingerprint yaml migrates on the next write. (tasks 155–156)
- **M20 — LLM chat** (branch `cosmic-native`): a chat overlay to ask any OpenAI-compatible LLM — local (Ollama, LM Studio) or hosted — for comments on the document: the client lives behind a small core seam (task 157), the base URL and model in the store and the API key in the OS keyring with a settings dialog (task 158), and a chat panel with a current-page-text toggle (task 159); the conversation belongs to the document being read and is dropped on a document switch (task 165). Streaming and vision are later milestones. (tasks 157–159, 165)
- **M21 — Publish-readiness** (branch `master`): the repo gates and on-ramps itself before it goes public — GitHub Actions runs the project's own gate (`just check`: fmt, clippy `-D warnings`, tests) on every push and pull request, installing only what the runner image lacks (task 160); the README becomes the on-ramp — recursive-submodule clone (task 161), every build and runtime dependency stated (task 162), the real repo URL and the CI badge (task 164); the public texts say "written in Rust" instead of the false "pure Rust" (task 163), and Cargo.toml gains the repo metadata (task 164). (tasks 160–164)
- **M22 — Chat markdown and scroll stability** (branch `master`): the assistant's chat replies render as markdown — iced's own markdown widget behind libcosmic's `markdown` feature (task 166): bold, italic, strikethrough, inline code, code blocks, headings, lists, tables, quotes; a link opens in the default browser; the user's own turns stay plain text. And the document keeps its place when the chat panel opens or a search starts: the view tree's shape stays stable across those toggles, so iced never rebuilds the scrollable's subtree and loses the offset (task 167). Streaming and syntax highlighting stay later milestones. (tasks 166–167)
- **M23 — Search responsiveness** (branch `master`): the search field's queries settle with the typing instead of running per keystroke — the query text shows as typed, and the whole-document search runs once after a short pause, on an interval tick the app already knows how to subscribe (task 063's pattern). A background-thread search stays a later option. (task 168)
- **M24 — Text selection** (branch `master`): the reader selects text on the page with the cursor, as on a website — press and drag highlights the range, double-click selects the word, the selection crosses pages, a context menu offers Copy, and Ctrl+C copies (tasks 169–172) — all built on the extracted text geometry the search highlights already use. And the selection reaches the LLM by an explicit action: a menu row and a hotkey quote it into the chat draft, which the user edits before sending (task 173, owner decision 2026-12-10).
- **M25 — EPUB** (branch `epub`): provoli reads EPUB — rbook parses the container (metadata, EPUB3 nav + NCX TOC, ordered chapters) behind a core seam parallel to the PDF one (task 178); the book view shows the chapter TOC in the left pane and chapter text in the main pane, and the desktop entry claims `application/epub+zip` (task 179). A time-boxed spike measures whether blitz (Servo's component crates, minus the browser) plus the pure-Rust vello_cpu rasterizer can render chapters to page images — a rendered-page mode gets filed only if the spike passes (task 180). The rendering seam is format-agnostic by design (XHTML in, RGBA pages out): EPUB first, other HTML-based formats later (owner decisions, 2026-12-12). (tasks 178–180)
- **M26 — Rendered book pages** (branch `epub`): the book view shows rendered pages instead of the flowed chapter text — the renderer seam the blitz spike proposed lives in core: a format-agnostic `PageSource` (XHTML in, RGBA pages out) with a thin PDF wrapper and a `BlitzPageSource` rastering on a worker thread with prefetched neighbors (task 184), and the book view's main pane consumes it with the PDF pane's viewport-scroll pagination (task 185). Carries the spike's conditions: the `=0.3.0-beta.7` pin recorded as the churn risk, the binary-size delta measured at landing, MSRV floor 1.96, CSS-styled inline SVG documented unsupported. (tasks 184–185)
- **M27 — Open-failure feedback** (branch `master`): a failed file
  open — a recents entry whose file moved away, a corrupt PDF or EPUB,
  an unreadable file — says so in the UI instead of only the log:
  clicking a moved file's recents entry did nothing visible (owner
  report 2026-12-13). The feedback is dismissible and never blocks the
  app. The milestone grew with the book's reading experience (tasks
  201–215): the notice reads cleanly for EPUBs too, the book's header
  settles on the chapter and the chat attaches the current chapter;
  the book gained the PDF's search (highlight + step-to-match, the
  current match standing out, starting where the reader is) and the
  selection's full PDF treatment — drag, across chapters,
  double-click word, context menu — with the page-frame rules refined
  along the way. (tasks 188, 201–215)

## Closed milestones
- M14 — closed 2026-12-08, version 0.1.4 -> 0.2.0
- M16 — closed 2026-12-09, version 0.2.5 -> 0.3.0
- M15 — closed 2026-12-09, version 0.3.0 -> 0.4.0
- M17 — closed 2026-12-09, version 0.4.1 -> 0.5.0
- M18 — closed 2026-12-09, version 0.5.3 -> 0.6.0
- M19 — closed 2026-12-09, version 0.6.0 -> 0.7.0
- M21 — closed 2026-12-10, version 0.7.8 -> 0.8.0
- M20 — closed 2026-12-10, version 0.8.1 -> 0.9.0
- M27 — closed 2026-12-15, version 0.9.50 -> 0.10.0
- M1 — closed 2026-12-15 (retroactive record, no version bump)
- M2 — closed 2026-12-15 (retroactive record, no version bump)
- M3 — closed 2026-12-15 (retroactive record, no version bump)
- M4 — closed 2026-12-15 (retroactive record, no version bump)
- M5 — closed 2026-12-15 (retroactive record, no version bump)
- M6 — closed 2026-12-15 (retroactive record, no version bump)
- M7 — closed 2026-12-15 (retroactive record, no version bump)
- M8 — closed 2026-12-15 (retroactive record, no version bump)
- M9 — closed 2026-12-15 (retroactive record, no version bump)
- M10 — closed 2026-12-15 (retroactive record, no version bump)
- M11 — closed 2026-12-15 (retroactive record, no version bump)
- M12 — closed 2026-12-15 (retroactive record, no version bump)
- M13 — closed 2026-12-15 (retroactive record, no version bump)
- M22 — closed 2026-12-15 (retroactive record, no version bump)
- M23 — closed 2026-12-15 (retroactive record, no version bump)
- M24 — closed 2026-12-15 (retroactive record, no version bump)
- M25 — closed 2026-12-15 (retroactive record, no version bump)
- M26 — closed 2026-12-15 (retroactive record, no version bump)
