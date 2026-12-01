# Architecture

provoli is a PDF viewer, that tries to be a simple pure rust app.

## Dependency rules
- pdf processing core is separated from UI
- no core code depends or is aware of UI
- UI calls core functions

## Module layout
- `src/core` — pdf processing (open, later: render, search, bookmarks) plus app persistence (recents); no UI types
- `src/ui` — iced app state and views; calls core

## Libraries
- iced for user interface
- tracing for logs
- pdf_oxide for pdf parsing, search and rendering

