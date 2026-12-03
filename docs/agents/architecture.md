# Architecture

provoli is a PDF viewer, that tries to be a simple pure rust app.

## Dependency rules
- pdf processing core is separated from UI
- no core code depends or is aware of UI
- UI calls core functions

## Module layout
- library (`src/lib.rs`) — the app as a library; the binary (`src/main.rs`) is a thin entry point that runs it. Task 023 introduced the split so the UI integration tests (`tests/ui/`) can drive the app headlessly.
- `src/app` — the iced application glue: the `Message` type, `boot`/`update`/`view`, and the background render task; wires `src/ui` state to `src/core` results
- `src/core` — pdf processing (open, later: render, search, bookmarks) plus app persistence (recents, state, user bookmarks) and COSMIC DE theme reading (`cosmic`); no UI types
- `src/ui` — iced app state and views, incl. the iced theme mapping (`theme`); calls core

## Libraries
- iced for user interface
- tracing for logs
- pdf_oxide for pdf parsing, search and rendering

