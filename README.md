# Provoli

A PDF viewer for the Linux desktop, built for the COSMIC desktop.
Pure Rust, a single binary, on the iced UI toolkit (libcosmic).

## Build

```sh
cargo build --release
```

The binary lands at `target/release/provoli` and needs no runtime
beyond the system's standard Wayland/Vulkan libraries.

## Install

A Debian package is in the works (see the project's task list, task
139); until then, install the binary directly:

```sh
install -Dm755 target/release/provoli "$HOME/.local/bin/provoli"
```

## License

GPL-3.0-only; see [LICENSE](LICENSE).
