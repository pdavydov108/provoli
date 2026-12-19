#!/bin/sh
# Install-test a built .deb the way a user would, inside ubuntu
# containers (task 226) — the dynamic half of the .deb's install
# testing. Task 225's static checker resolves the Depends on paper;
# this runs the real path: apt resolving the .deb against the
# distro's repos, dpkg's installed state, the file layout, ldd, the
# desktop entry, the file modes, and the purge. Host mode loops the
# target images: for each it starts a docker container with the .deb
# and this script mounted; the container-side mode (--container) runs
# the checks and prints one line per check. A failing check fails
# its image; any failing image fails the run — the host names the
# image, the container names the check.
#
# Usage: test-deb.sh <deb> [image...]   (images default: ubuntu:24.04
#        ubuntu:26.04 — the LTS releases the .deb targets)
#        test-deb.sh --container <deb>  (internal: the container-side mode)
#
# Prerequisites: docker (host mode); network for the image pull, apt,
# and the desktop-file-utils install the checks need.
set -eu

if [ "${1:-}" = "--container" ]; then
    deb=${2:?usage: test-deb.sh --container <deb>}
    [ -f "$deb" ] || { echo "no such .deb: $deb" >&2; exit 1; }

    fail=0
    fail_check() {
        echo "FAIL: $1" >&2
        fail=$((fail + 1))
    }

    # The base image's package lists are stale or absent.
    apt-get update >/dev/null 2>&1 || {
        echo "FAIL: apt-get update (infrastructure — the image or the network)" >&2
        exit 1
    }
    # The check tooling; the minimal image does not ship it.
    DEBIAN_FRONTEND=noninteractive apt-get install -y desktop-file-utils \
        >/dev/null 2>&1 || {
        echo "FAIL: apt-get install desktop-file-utils (infrastructure)" >&2
        exit 1
    }

    # The user's command, verbatim: apt resolves the .deb against the
    # distro's repos — where an unsatisfiable Depends surfaces.
    if install_out=$(DEBIAN_FRONTEND=noninteractive apt-get install -y "$deb" 2>&1); then
        echo "ok: apt-get install (the dependencies resolved)"
    else
        fail_check "apt-get install $deb"
        printf '%s\n' "$install_out" | tail -5 >&2
    fi

    # dpkg's view of the package.
    status=$(dpkg-query -W -f='${Status}' provoli 2>/dev/null || true)
    if [ "$status" = "install ok installed" ]; then
        echo "ok: dpkg status install ok installed"
    else
        fail_check "dpkg status (got: ${status:-<no answer>})"
    fi

    # The file layout the package promises (task 139's contract): the
    # binary, the desktop entry, the docs the images let through, the
    # icon. The .deb ships /usr/share/doc/provoli/license too, but
    # both target images' dpkg config (/etc/dpkg/dpkg.cfg.d/excludes)
    # path-excludes /usr/share/doc/* except copyright and changelog.*
    # — distro image-size policy, not a package defect (dpkg -L still
    # lists the excluded files), so the layout asserts only what the
    # images actually unpack. The icon tree's size-dir naming is a
    # separate concern (task 227): assert presence, not the names;
    # the desktop entry's Icon= resolves via the standard-named
    # scalable svg.
    for f in /usr/bin/provoli \
             /usr/share/applications/dev.pablo.provoli.desktop \
             /usr/share/doc/provoli/copyright \
             /usr/share/doc/provoli/changelog.gz \
             /usr/share/icons/hicolor/scalable/apps/dev.pablo.provoli.svg; do
        if [ -f "$f" ]; then
            echo "ok: $f"
        else
            fail_check "missing file: $f"
        fi
    done

    # Every NEEDED library resolves on this distro. ldd's exit status
    # matters: on a missing or non-dynamic file ldd fails, and its
    # error text must not read as a pass — an earlier draft piped only
    # into grep, so a missing binary reported "ok". The unresolved
    # lines are printed with the failure, so the log names the library
    # (or the glibc version node) instead of just the category.
    if ldd_out=$(ldd /usr/bin/provoli 2>&1); then
        unresolved=$(printf '%s\n' "$ldd_out" | grep "not found" || true)
        if [ -n "$unresolved" ]; then
            fail_check "ldd: unresolved libraries"
            printf '%s\n' "$unresolved" >&2
        else
            echo "ok: ldd (all NEEDED libraries resolve)"
        fi
    else
        fail_check "ldd: $(printf '%s\n' "$ldd_out" | head -1)"
    fi

    # The desktop entry validates.
    if desktop-file-validate /usr/share/applications/dev.pablo.provoli.desktop; then
        echo "ok: desktop-file-validate"
    else
        fail_check "desktop-file-validate"
    fi

    # Standard package permissions: the binary 755, the data 644.
    check_mode() {
        # check_mode <path> <mode>
        actual=$(stat -c '%a' "$1" 2>/dev/null || echo '?')
        if [ "$actual" = "$2" ]; then
            echo "ok: $1 mode $2"
        else
            fail_check "$1 mode (got: $actual, want $2)"
        fi
    }
    check_mode /usr/bin/provoli 755
    check_mode /usr/share/applications/dev.pablo.provoli.desktop 644
    check_mode /usr/share/doc/provoli/copyright 644

    # The purge leaves no trace: no package state, no files.
    if DEBIAN_FRONTEND=noninteractive apt-get purge -y provoli >/dev/null 2>&1; then
        status=$(dpkg-query -W -f='${Status}' provoli 2>/dev/null || true)
        case $status in
            "" | *not-installed*)
                echo "ok: purge (dpkg status: ${status:-<gone>})" ;;
            *)
                fail_check "purge left the package in state: $status" ;;
        esac
        if [ -e /usr/share/applications/dev.pablo.provoli.desktop ]; then
            fail_check "purge left /usr/share/applications/dev.pablo.provoli.desktop"
        else
            echo "ok: purge (the desktop entry is gone)"
        fi
    else
        fail_check "apt-get purge provoli"
    fi

    if [ "$fail" -gt 0 ]; then
        echo "container: $fail check(s) failed" >&2
        exit 1
    fi
    echo "container: all checks passed; the package installed, verified, and purged cleanly"
    exit 0
fi

deb=${1:?usage: test-deb.sh <deb> [image...]}
shift
if [ "$#" -gt 0 ]; then
    images="$*"
else
    images="ubuntu:24.04 ubuntu:26.04"
fi

[ -f "$deb" ] || { echo "no such .deb: $deb" >&2; exit 1; }
command -v docker >/dev/null 2>&1 || { echo "missing tool: docker" >&2; exit 1; }

# Both mounts need absolute paths (the invocation may be relative),
# and the container-side mode needs this script inside the container.
deb_abs=$(cd "$(dirname "$deb")" && pwd)/$(basename "$deb")
self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")

failed=0
for image in $images; do
    echo "=== $image ==="
    if ! docker run --rm \
            -v "$deb_abs:/work/provoli.deb:ro" \
            -v "$self:/work/test-deb.sh:ro" \
            "$image" \
            sh /work/test-deb.sh --container /work/provoli.deb; then
        failed=$((failed + 1))
    fi
    echo
done

if [ "$failed" -gt 0 ]; then
    echo "$failed image(s) failed the install test" >&2
    exit 1
fi
echo "all images installed, verified, and purged the .deb cleanly"