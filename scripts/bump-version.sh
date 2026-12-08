#!/bin/sh
# Bump Cargo.toml's package version. The .deb's version rides on it
# (scripts/make-deb.sh, task 139), so each done task (patch) and
# each closed milestone (minor) yields a uniquely versioned .deb
# and dpkg upgrades stay monotonic. The major is never bumped by a
# script — it is a manual release decision (rules.md, Versioning).
#
#   sh scripts/bump-version.sh patch   # a task was done (just task-done)
#   sh scripts/bump-version.sh minor   # a milestone closed (just milestone-done)
set -eu

mode="${1:-}"
case "$mode" in
  patch | minor) ;;
  *) echo "usage: sh scripts/bump-version.sh {patch|minor}" >&2; exit 1 ;;
esac

v=$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"/\1/p' Cargo.toml)
[ -n "$v" ] || { echo "bump-version: no parseable version line in Cargo.toml" >&2; exit 1; }

a=${v%%.*}
rest=${v#*.}
m=${rest%%.*}
p=${rest##*.}
if [ "$mode" = patch ]; then
  nv="$a.$m.$((p + 1))"
else
  nv="$a.$((m + 1)).0"
fi

sed -i "s/^version = \"$v\"$/version = \"$nv\"/" Cargo.toml
new=$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"/\1/p' Cargo.toml)
[ "$new" = "$nv" ] || { echo "bump-version: the bump did not land (got $new, want $nv)" >&2; exit 1; }
echo "Cargo.toml version: $v -> $new"
