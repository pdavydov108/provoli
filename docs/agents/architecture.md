# Architecture

provoli is a PDF viewer, that tries to be a simple pure rust app.

## Dependency rules
- pdf processing core is separated from UI
- no core code depends or is aware of UI
- UI calls core functions

## Module layout
- library (`src/lib.rs`) — the app as a library; the binary (`src/main.rs`) is a thin entry point that runs it. Task 023 introduced the split so the UI integration tests (`tests/ui/`) can drive the app headlessly.
- `build.rs` — the build script (task 153): captures the About panel's build facts at compile time — the git branch, commit, and dirty flag via std-only git calls, the profile from cargo — and passes them to the code as environment variables (`PROVOLI_GIT_BRANCH` et al). Any git failure degrades to "unknown" and never fails the build, so a build from a source outside a repo still compiles.
- `src/app.rs` — the cosmic application glue (task 101): the `cosmic::Application` impl (`init`/`update`/`view`, the header's `header_start` File menu + `header_end` search/jump, task 102; the menu's `HeaderAction` publishing app messages, its responsive state on the `Message::Surface` channel), the `Message` type, the free `update`/`view` the UI integration tests drive, and the background render task; wires `src/ui` state to `src/core` results. The persistent stores (recents, state, user bookmarks) are read and written by the `ui::App` methods this module calls; bookmarks and recents are keyed by the document's canonical path — absolute, symlink-resolved (`document_key`, task 096) — so the same physical file opened via different path strings maps to one entry, while `document_path` stays the raw open path for display
- `src/core` — pdf processing (open, render, search, bookmarks,
  properties) plus app persistence (recents, state, user bookmarks,
  on the shared `store` yaml-file mechanics, task 149), the
  document's content fingerprint (`fingerprint`, task 155): size,
  the first and last 64 KiB, and the page count folded into a stable
  identity, so a bookmark entry survives moving or renaming the file,
  the text selection's geometry (`selection`, task 169): the per-page
  extracted text and the per-glyph boxes behind the point-to-char hit
  test and the selected range's rect list — the same per-glyph mapping
  the search highlights live under,
  the EPUB book (`epub`, task 178: rbook parsing behind the seam —
  metadata, the nav-or-NCX table of contents, and the spine's chapters
  as extracted text, the XHTML tokenized with quick-xml; no rbook type
  leaves the module),
  the rendered-page seam (`pages`, task 184: the format-agnostic
  `PageSource` — pages addressed by unit, a thin PDF wrapper and the
  blitz-backed book pages of task 180's spike, lazily resolved per
  chapter on a worker thread and rasterized with vello_cpu; the
  blitz/anyrender/peniko/fontique stack lives here and nowhere else,
  and the seam's own API carries no blitz type — the one bounded
  exception is `ZipNet::new`, which takes an `rbook::Epub` for the
  example harness while app code never sees an rbook type),
  the chat's settings (`chat`, task 158: the base URL and the model,
  persisted as `chat.yaml` on the same `store` mechanics — never the
  API key), the LLM client (`llm`, task 157): any OpenAI-compatible
  endpoint behind the `Backend` seam — the async-openai wire types
  stay inside the module, the UI sees only messages, requests, and
  displayable errors — and the API key's store (`secrets`, task 158):
  the OS keyring behind the `KeyStore` seam (tests substitute a fake,
  so no headless test touches D-Bus), with the resolution order an
  `OPENAI_API_KEY` env override, then the keyring, then no key;
  no UI types. (The COSMIC DE theme reading it carried — `cosmic` — was deleted by task 101: the theme is libcosmic's own.)
- `src/ui` — the app state (`state`) and the window's layout
  (`view`, whose `panes_row` reads an `App` and builds the whole
  body — task 150), plus the ui-internal split task 124 introduced:
  `left_view`, `main_view`, `menu_bar`, `properties`, `about`,
  `chat_settings` (task 158: the chat's settings dialog — base URL,
  model, and the API key's state — sharing the popups' chrome), and
  `chat` (task 159: the chat panel — the session's history, the send
  through the `llm` seam, the page-context toggle — docked over the
  panes as a non-modal iced `Stack`, so placement stays a view-only
  change); calls core

## Libraries
- libcosmic (the cosmic iced fork) for user interface
- tracing for logs
- pdf_oxide for pdf parsing, search and rendering
- rbook for epub parsing (task 178)
- blitz (+ anyrender/vello_cpu) for rendered epub pages (task 184, the
  M26 promotion of task 180's spike; pinned `=0.3.0-beta.7`, rationale
  in `memory/decisions.md`)

