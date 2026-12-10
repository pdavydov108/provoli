<p align="center">
  <img src="assets/icons/dev.pablo.provoli-small.svg" alt="Provoli icon" width="96">
</p>

# Provoli

A PDF viewer for the Linux desktop, built for the COSMIC desktop
(wayland-first). Pure Rust, a single binary, on the iced UI toolkit
(the libcosmic fork).

<p align="center">
  <img src="assets/screenshot.png" alt="Provoli with a document open">
</p>

## Features

- Two panes: the document next to page thumbnails, bookmarks, or the
  outline — the side pane toggles with F9
- Page navigation, a jump-to-page field, zoom, and in-document search
- Bookmarks, saved per document, and a remembered window layout
- Independent windows side by side (Ctrl+Shift+N)

## Build

The vendored platform (`vendor/libcosmic`) is a git submodule with
nested submodules of its own (`iced`, `cosmic-icons`) — a plain clone
leaves it empty and the path deps unresolvable, so clone with
`--recurse-submodules`:

```sh
git clone --recurse-submodules <repository-url>
cd provoli
cargo build --release
```

On an existing clone, `git submodule update --init --recursive` fetches
the nested submodules.

The binary lands at `target/release/provoli` and needs no runtime
beyond the system's standard Wayland/Vulkan libraries.

## Run

```sh
./target/release/provoli path/to/document.pdf
```

Without an argument the app opens with an empty view; Ctrl+O opens a
file from a picker.

## Install

**As a .deb** — the recipe builds the package under `dist/` and
installs it (the install step needs root):

```sh
just deb
just deb-install
```

The package installs the desktop entry — whose `MimeType` field lists
PDFs — and the hicolor icon tree, so provoli appears in the app list
with its own icon and as a candidate opener for PDF files.

**As a bare binary** — no packaging, just the executable:

```sh
install -Dm755 target/release/provoli "$HOME/.local/bin/provoli"
```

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
