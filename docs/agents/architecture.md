# Architecture

provoli is a PDF viewer, that tries to be simple pure rust app.

## Dependency rules
- pdf processing core is separated from UI
- no core code depends or is avare of UI
- UI calls core functions

## Libraries
- iced for user interface
- trace for logs
- pdf oxide for pdf parsing, search and rendering

