# Provoli

A PDF viewer for the Linux desktop, built for the COSMIC desktop
(wayland-first). Pure Rust, a single binary, on the iced UI toolkit
(the libcosmic fork).

## Build

```sh
cargo build --release
```

The binary lands at `target/release/provoli` and needs no runtime
beyond the system's standard Wayland/Vulkan libraries.

## Install

A Debian package is planned; until then, install the binary
directly:

```sh
install -Dm755 target/release/provoli "$HOME/.local/bin/provoli"
```

## License

GPL-3.0-only; see [LICENSE](LICENSE).
