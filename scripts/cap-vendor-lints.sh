#!/bin/sh
# Cap lints on the vendored platform (vendor/libcosmic).
#
# cargo treats path dependencies as "local": it prints their rustc
# warnings on every build (crates.io deps get `--cap-lints warn`), and
# `cargo clippy` builds them with plain rustc — the clippy driver only
# lints workspace members (provoli). The vendored platform is not code
# we lint, so this RUSTC_WRAPPER (exported by the justfile) appends
# `--cap-lints allow` to every unit whose sources live under
# vendor/libcosmic/, leaving provoli's lints — and the clippy step's
# `-D warnings` — intact.
for a in "$@"; do
    case "$a" in
        vendor/libcosmic/*|*/vendor/libcosmic/*)
            exec "$@" --cap-lints allow
            ;;
    esac
done
exec "$@"
