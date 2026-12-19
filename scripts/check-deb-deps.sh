#!/bin/sh
# Resolve a built .deb's Depends against each target distro's package
# index (task 225) — the static half of the .deb's install testing, no
# container or VM needed. For every suite it fetches the distro's
# main/binary-amd64 Packages index from archive.ubuntu.com, looks each
# Depends package up, and compares the available version against the
# declared constraint with dpkg --compare-versions. It prints one line
# per dependency and exits non-zero naming every distro + package that
# is MISSING or TOO-OLD — an over-pinned constraint fails here before
# any user ever meets it at an apt prompt.
#
# Usage: check-deb-deps.sh <deb> [suite...]   (suites default: noble resolute)
#
# Scope notes: only Depends is checked (Recommends degrade gracefully —
# apt skips what it cannot satisfy); one constraint per package is
# supported (no "a | b" alternatives, no "(>= 1), (<< 2)" pairs — none
# in packaging/control today). The index is the release pocket: point
# releases only ever raise versions, so it is a conservative floor.
# Prerequisites: curl, xz, the dpkg tools, awk.
set -eu

# The distro index mirror; overridable for offline testing of the script itself.
MIRROR=${CHECK_DEB_DEPS_MIRROR:-https://archive.ubuntu.com/ubuntu}
ARCH=amd64

for tool in curl xz dpkg-deb dpkg awk; do
    command -v "$tool" >/dev/null 2>&1 || { echo "missing tool: $tool" >&2; exit 1; }
done

deb=${1:?usage: check-deb-deps.sh <deb> [suite...]}
shift
if [ "$#" -gt 0 ]; then
    suites="$*"
else
    suites="noble resolute"
fi

[ -f "$deb" ] || { echo "no such .deb: $deb" >&2; exit 1; }

pkg_name=$(dpkg-deb -f "$deb" Package)
pkg_version=$(dpkg-deb -f "$deb" Version)
depends=$(dpkg-deb -f "$deb" Depends)

echo "$pkg_name $pkg_version ($deb)"
# dpkg-deb -f on a missing field prints nothing and exits 0; a .deb
# without a Depends field declares no dependencies, so there is
# nothing to resolve — say so rather than silently reporting zero.
if [ -z "$depends" ]; then
    echo "Depends: (none declared)"
    echo
    echo "all dependencies resolve"
    exit 0
fi
echo "Depends: $depends"
echo

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT INT TERM

failed=0

for suite in $suites; do
    index="$root/$suite"
    echo "fetching $suite's $ARCH index ..."
    curl -fsSL "$MIRROR/dists/$suite/main/binary-$ARCH/Packages.xz" \
        | xz -dc > "$index" || {
        echo "fetch failed for suite '$suite' — unknown suite or no network?" >&2
        exit 1
    }

    echo "$suite:"
    # Split on commas only; spaces inside a constraint stay put. The
    # splitting happens once, at the loop's evaluation, so IFS is
    # restored after the loop rather than juggled inside it.
    old_ifs=$IFS
    IFS=,
    # shellcheck disable=SC2086  # word splitting on commas is the point
    for dep in $depends; do
        dep=$(printf '%s' "$dep" | sed 's/^[[:space:]]*//;s/[[:space:]]*$//')
        [ -n "$dep" ] || continue
        name=${dep%% *}
        constraint=${dep#"$name"}
        constraint=$(printf '%s' "$constraint" | sed 's/^[[:space:]]*//')

        avail=$(awk -v pkg="$name" '
            /^Package:/ { cur = $2 }
            cur == pkg && /^Version:/ { print $2; exit }
        ' "$index")

        if [ -z "$avail" ]; then
            echo "  $dep: MISSING (not in $suite/main)"
            failed=$((failed + 1))
        elif [ -z "$constraint" ]; then
            echo "  $dep: OK ($avail available)"
        else
            op_ver=$(printf '%s' "$constraint" | tr -d '()')
            op=${op_ver%% *}
            ver=${op_ver#"$op"}
            ver=$(printf '%s' "$ver" | sed 's/^[[:space:]]*//')
            case $op in
                '<')  rel=lt ;; '<=' ) rel=le ;; '='  ) rel=eq ;;
                '>=' ) rel=ge ;; '>'  ) rel=gt ;;
                *)
                    echo "  $dep: unsupported operator '$op'" >&2
                    exit 1
                    ;;
            esac
            if dpkg --compare-versions "$avail" "$rel" "$ver"; then
                echo "  $dep: OK ($avail available)"
            else
                echo "  $dep: TOO-OLD ($avail available, need $op $ver)"
                failed=$((failed + 1))
            fi
        fi
    done
    IFS=$old_ifs
    echo
done

if [ "$failed" -gt 0 ]; then
    echo "$failed unsatisfiable dependenc$([ "$failed" -eq 1 ] && echo y || echo ies)" >&2
    exit 1
fi
echo "all dependencies resolve"