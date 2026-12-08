#!/bin/sh
# Close a milestone once all of its tasks are done: record it in
# tasks/ROADMAP.md's "Closed milestones" (created on first use) and
# bump the minor version (scripts/bump-version.sh). Guarded: it
# refuses a milestone that is already recorded or still has tasks in
# tasks/backlog, tasks/doing, or tasks/blocked (withdrawn tasks sit
# in tasks/done and never block a close). Records append at the end
# of the file — keep "Closed milestones" the last section of
# ROADMAP.md. The caller commits the result as a chore (rules.md,
# step 7 / Versioning).
#
#   sh scripts/close-milestone.sh <milestone number>
set -eu

n="${1:-}"
# A milestone number carries no leading zero: "014" is rejected
# outright rather than normalized (its unnormalized spelling could
# never match a "- M14 " record and slip past the already-closed
# guard). "0" is rejected too — M0 does not exist.
case "$n" in
  '' | *[!0-9]* | 0*) echo "usage: sh scripts/close-milestone.sh <milestone number>" >&2; exit 1 ;;
esac

roadmap=tasks/ROADMAP.md
[ -f "$roadmap" ] || { echo "close-milestone: $roadmap not found" >&2; exit 1; }
if sed -n '/^## Closed milestones/,$p' "$roadmap" | grep -q "^- M$n "; then
  echo "M$n is already closed ($roadmap)" >&2
  exit 1
fi
open=$(grep -rl "^milestone: M$n$" tasks/backlog tasks/doing tasks/blocked 2>/dev/null || true)
if [ -n "$open" ]; then
  echo "M$n still has open tasks:" >&2
  printf '%s\n' "$open" >&2
  exit 1
fi

old=$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"/\1/p' Cargo.toml)
sh scripts/bump-version.sh minor
grep -q '^## Closed milestones' "$roadmap" || printf '\n## Closed milestones\n' >> "$roadmap"
new=$(sed -n 's/^version = "\([0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*\)"/\1/p' Cargo.toml)
printf -- '- M%s — closed %s, version %s -> %s\n' "$n" "$(date +%F)" "$old" "$new" >> "$roadmap"
echo "Milestone M$n closed in $roadmap (version $old -> $new)."
