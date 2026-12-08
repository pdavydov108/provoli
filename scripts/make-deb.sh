#!/bin/sh
# Build provoli's .deb (task 139). Stages the release binary, the
# desktop entry, and the hicolor icon tree into a throwaway package
# root, derives the NEEDED-library part of `Depends` with
# dpkg-shlibdeps (pinned from the system's shlibs files), substitutes
# it with the version (from Cargo.toml, so the package cannot drift
# from the source) and the installed size into packaging/control, and
# builds with dpkg-deb. Prints the resulting .deb's path.
# Prerequisites beyond the build toolchain: jq (reads the version from
# cargo metadata) and the Debian packaging tools (dpkg-shlibdeps,
# dpkg-deb).
set -eu

# Standard package permissions: directories 755, files 644.
umask 022

cd "$(dirname "$0")/.."

# /bin/sh is dash: no here-strings, so the JSON goes through a pipe.
version=$(printf '%s\n' "$(cargo metadata --no-deps --format-version 1)" \
    | jq -r '.packages[0].version')

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT INT TERM

stage="$root/debian/provoli"
mkdir -p "$stage/DEBIAN" "$stage/usr/bin" \
    "$stage/usr/share/applications" "$stage/usr/share/doc/provoli" \
    "$stage/usr/share/icons/hicolor"

install -m755 target/release/provoli "$stage/usr/bin/provoli"
# Ship the staged copy stripped (the policy norm); the target/ binary
# is left as built.
strip --strip-unneeded "$stage/usr/bin/provoli"
install -m644 packaging/dev.pablo.provoli.desktop "$stage/usr/share/applications/"
cp -r assets/icons/hicolor/. "$stage/usr/share/icons/hicolor/"
install -m644 packaging/copyright "$stage/usr/share/doc/provoli/copyright"
install -m644 LICENSE "$stage/usr/share/doc/provoli/license"

# The changelog dpkg records for this install. `-n` keeps the gzip
# header reproducible (no name/timestamp); the body's date line is the
# build's, so the file is not byte-identical across days.
# A native package (no -revision in the version) names its changelog
# changelog.gz, not changelog.Debian.gz.
printf 'provoli (%s) unstable; urgency=low\n\n  * Release build.\n\n -- Pablo <pdavydov108@gmail.com>  %s\n' \
    "$version" "$(date -R)" | gzip -9n \
    > "$stage/usr/share/doc/provoli/changelog.gz"

# dpkg-shlibdeps wants a debian/ build tree: a control that carries a
# Source stanza (its parser requires one) plus the package directory.
{
    printf 'Source: provoli\nSection: utils\nPriority: optional\n'
    printf 'Maintainer: Pablo <pdavydov108@gmail.com>\n\n'
    cat packaging/control
} > "$root/debian/control"
# dpkg-shlibdeps locates debian/ relative to the CWD, so run it from
# the temp root in a subshell (the cd must not leak into the rest).
(
    cd "$root"
    dpkg-shlibdeps -Tdebian/substvars debian/provoli/usr/bin/provoli
)
shlibs=$(sed -n 's/^shlibs:Depends=//p' "$root/debian/substvars")

# Policy's installed size: the sum over files, each rounded up to KiB.
size=$(find "$stage" -type f -printf '%s\n' \
    | awk '{ s += int(($1 + 1023) / 1024) } END { print s }')

# The binary's control: the template with its three fields filled.
# The template's comment lines are developer notes about the template,
# not control metadata, so the installed control carries fields only.
sed -e "s/\${version}/$version/" \
    -e "s/\${size}/$size/" \
    -e "s/\${shlibs:Depends}/$shlibs/" \
    packaging/control | grep -v '^[[:space:]]*#' > "$stage/DEBIAN/control"

mkdir -p dist
out="dist/provoli_${version}_amd64.deb"
dpkg-deb --build --root-owner-group "$stage" "$out" >/dev/null
echo "$out"
