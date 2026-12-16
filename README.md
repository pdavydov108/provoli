<p align="center">
  <img src="assets/icons/dev.pablo.provoli-small.svg" alt="Provoli icon" width="96">
</p>

# Provoli

[![CI](https://github.com/pdavydov108/provoli/actions/workflows/ci.yml/badge.svg)](https://github.com/pdavydov108/provoli/actions/workflows/ci.yml)
[![Coverage](https://img.shields.io/endpoint?url=https%3A%2F%2Fraw.githubusercontent.com%2Fpdavydov108%2Fprovoli%2Fcoverage%2Fcoverage.json)](https://github.com/pdavydov108/provoli/actions/workflows/coverage.yml)
[![Built with Qwen](https://img.shields.io/badge/built_with-Qwen-6C4CF1?style=flat-square)](https://chat.qwen.ai/)

A simple reader for the Linux desktop, built for the
[COSMIC desktop](https://system76.com/cosmic). The name provoli
comes from Greek Προβολή (projection, view). A single binary,
written in Rust, on the iced UI toolkit (the
[libcosmic](https://github.com/pop-os/libcosmic) fork).

<p align="center">
  <img src="assets/minimal.png" alt="Provoli with a document open">
</p>

## Features

- Minimalistic design that follows COSMIC DE style as much as possible
- [PDF oxide](https://github.com/yfedoseev/pdf_oxide) as PDF parser
- EPUB books alongside PDFs — the chapter table of contents in the
  side pane, chapters rendered to pages with the same pagination,
  search with highlights, a text selection that crosses chapters,
  and the chat attaching the current chapter
- Searching, jump-to-page, zoom, etc
- Bookmarks, saved per document, and a remembered window layout
- Two panes (evince style): the document next to page thumbnails, bookmarks, or the
  outline
- Text selection: drag across pages, double-click a word, copy it, or
  quote it into the chat draft
- Integration with any LLM provider or agent (OpenAI API connector)

<p align="center">
  <img src="assets/bookmarks.png" alt="Bookmarks window">
</p>

<p align="center">
  <img src="assets/llm_chat.png" alt="Local LLM chat">
</p>

<p align="center">
  <img src="assets/searching.png" alt="Searching in the document">
</p>

## Build

Building needs a Rust toolchain new enough for edition 2024 (1.85 or
newer), a C compiler with cmake (the TLS stack's aws-lc compiles C at
build time, hopefully this will disappear in the future), and the
system's libxkbcommon development files (Debian/Ubuntu:
`libxkbcommon-dev`).

The vendored platform (`vendor/libcosmic`) is a git submodule with
nested submodules of its own (`iced`, `cosmic-icons`) — a plain clone
leaves it empty and the path deps unresolvable, so clone with
`--recurse-submodules`:

```sh
git clone --recurse-submodules https://github.com/pdavydov108/provoli.git
cd provoli
cargo build --release
```

On an existing clone, `git submodule update --init --recursive` fetches
the nested submodules.

The binary lands at `target/release/provoli`. The app is Wayland
only — no X11 backend is built in — so it needs a Wayland session:
COSMIC, GNOME, KDE, or any wlroots-based compositor. It links against
only the C runtime (libc, libm, libgcc_s) and libxkbcommon
(`libxkbcommon.so.0`); the Wayland/EGL/Vulkan stack
(libwayland-client, libwayland-egl, libEGL, libvulkan) is dlopen'd at
runtime — any Wayland desktop carries it — and the .deb declares every
piece in its `Depends`.

## Install

**As a .deb** — the recipe builds the package under `dist/` and
installs it (the install step needs root; the build recipe itself
needs `just`, jq, and the dpkg tools):

```sh
just deb
just deb-install
```

The package installs the desktop entry — whose `MimeType` field lists
PDFs and EPUBs — and the hicolor icon tree, so provoli appears in the
app list with its own icon and as a candidate opener for PDF and EPUB
files.

The file picker runs through xdg-desktop-portal, falling back to
zenity; the package recommends xdg-desktop-portal-gtk or zenity, and
most desktops already carry one. With neither installed, open files
from the command line instead: `provoli path/to/document.pdf`.

## Shortcuts

| Key | Action |
| --- | --- |
| Ctrl+O | Open a file |
| Ctrl+Shift+N | New window |
| Ctrl+Shift+Q | Quote the selection into the chat draft |
| Ctrl+C | Copy the selection |
| Page Up / Page Down | Previous / next page |
| Ctrl+Home / Ctrl+End | First / last page |
| Ctrl+= / Ctrl+- | Zoom in / out |
| Ctrl+0 | Reset zoom |
| Ctrl+F | Search in the document |
| Ctrl+L | Jump to a page |
| F9 | Toggle the side pane |

The rows the menus carry show their binding right-aligned in the menu
itself.

## Development

```sh
just check   # the gate: tests, rustfmt, clippy (-D warnings)
just test    # tests only
just fmt     # rustfmt
just visual  # build, launch, screenshot, kill — for UI changes
```

The repo works through small tasks (`tasks/`), each verified by
`just check` before it lands; `docs/agents/` holds the workflow rules
and the architecture notes.

The code and tests themselves are written by an agent running a local
Qwen model (27B parameters, llama.cpp): the owner files the tasks,
reviews the diffs, and cuts the releases. The Built-with-Qwen badge
credits the model that wrote the diffs — the review is human.

## License

GPL-3.0-only; see [LICENSE](LICENSE).
