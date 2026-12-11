<p align="center">
  <img src="assets/icons/dev.pablo.provoli-small.svg" alt="Provoli icon" width="96">
</p>

# Provoli

[![CI](https://github.com/pdavydov108/provoli/actions/workflows/ci.yml/badge.svg)](https://github.com/pdavydov108/provoli/actions/workflows/ci.yml)

A simple reader for the Linux desktop, built for the 
[COSMIC desktop](https://system76.com/cosmic). The name provoli 
comes from greek Προβολή (projection, view). A single binary, 
written in Rust, on the iced UI ([libcosmic](https://github.com/pop-os/libcosmic) 
version).

<p align="center">
  <img src="assets/screenshot.png" alt="Provoli with a document open">
</p>

## Features

- Minimalistic design that follow COSMIC DE style as much as possible
- [PDF oxide](https://github.com/yfedoseev/pdf_oxide) as PDF parser
- Searching, jump-to-page, zoom, etc
- Bookmarks, saved per document, and a remembered window layout
- Two panes (evince style): the document next to page thumbnails, bookmarks, or the
  outline.
- Any LLM provider or agent integration (OpenAI API connector)

## Build

Building needs a Rust toolchain new enough for edition 2024 (1.85 or
newer), a C compiler with cmake (the TLS stack's aws-lc compiles C at
build time, hopefully this will disappear in the future), and the system libxkbcommon's development files
(Debian/Ubuntu: `libxkbcommon-dev`).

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

The binary lands at `target/release/provoli`. It hard-links only the C
runtime (libc, libm, libgcc_s) and libxkbcommon (`libxkbcommon.so.0`);
the Wayland/EGL/Vulkan stack (libwayland-client, libwayland-egl,
libEGL, libvulkan) is dlopen'd at runtime — any COSMIC desktop carries
it, and the .deb declares every piece in its `Depends`.

## Install

**As a .deb** — the recipe builds the package under `dist/` and
installs it (the install step needs root; the build recipe itself
needs `just`, jq, and the dpkg tools):

```sh
just deb
just deb-install
```

The package installs the desktop entry — whose `MimeType` field lists
PDFs — and the hicolor icon tree, so provoli appears in the app list
with its own icon and as a candidate opener for PDF files.

## Shortcuts

| Key | Action |
| --- | --- |
| Ctrl+O | Open a file |
| Ctrl+Shift+N | New window |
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

## License

GPL-3.0-only; see [LICENSE](LICENSE).
