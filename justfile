# The vendored platform (vendor/libcosmic, a path dep) is "local" to
# cargo, so its rustc warnings flood every build (they look like clippy
# noise, but path deps build with plain rustc — clippy-driver only lints
# workspace members). The wrapper caps lints on the vendored crates only;
# provoli's own lints (incl. the clippy step's -D warnings) stay intact.
export RUSTC_WRAPPER := justfile_directory() + "/scripts/cap-vendor-lints.sh"

build:
	cargo build

check:
	cargo test
	cargo fmt --check
	cargo clippy --workspace --all-targets -- -D warnings

test:
	cargo test

fmt:
	cargo fmt

# Local coverage run: cargo-llvm-cov's summary table (per-file line
# coverage; the CI coverage job publishes the total to the badge).
# One-time setup the CI runner gets for free: `cargo install
# cargo-llvm-cov` and `rustup component add llvm-tools-preview`.
# Browsable report: `cargo llvm-cov --html --open`; faster repeat
# runs: add `--no-clean`. cargo-llvm-cov replaces RUSTC_WRAPPER, so
# the vendor-lint cap above does not apply — expect warning noise
# from vendored crates.
coverage:
	cargo llvm-cov --workspace

task-start id:
	@test -z "$(ls tasks/doing)" || (echo "already doing: $(ls tasks/doing)"; exit 1)
	@test -f tasks/backlog/{{id}}.md || (echo "task {{id}}.md does not exist"; exit 1)
	git mv tasks/backlog/{{id}}.md tasks/doing/

# Closing a task: green check, move the task file to tasks/done/,
# then bump the patch version — the .deb's version rides on
# Cargo.toml (task 146), so each done task yields a uniquely
# versioned .deb. Commit the bumped line with the task (rules.md,
# step 7).
task-done:
	@n=$(ls tasks/doing/*.md 2>/dev/null | wc -l); [ "$n" -eq 1 ] || { echo "expected exactly one task in tasks/doing/ (found $n)"; exit 1; }
	just check
	git mv tasks/doing/*.md tasks/done/
	@sh scripts/bump-version.sh patch

task-block reason:
	@n=$(ls tasks/doing/*.md 2>/dev/null | wc -l); [ "$n" -eq 1 ] || { echo "expected exactly one task in tasks/doing/ (found $n)"; exit 1; }
	echo "\n## Blocked\n{{reason}}" >> tasks/doing/*.md
	git mv tasks/doing/*.md tasks/blocked/

# Close a milestone once all its tasks are done (task 146): record
# it in tasks/ROADMAP.md's "Closed milestones" and bump the minor
# version (the major stays manual). Commit the result as a chore.
milestone-done n:
	@sh scripts/close-milestone.sh {{n}}

# Build the .deb (task 139) and print its path. The staging and
# metadata live in scripts/make-deb.sh, the package files in
# packaging/; the version comes from Cargo.toml.
deb:
	@cargo build --release
	@sh scripts/make-deb.sh

# The .deb's version: Cargo.toml is the single source of truth (task
# 139), so deb-install targets exactly the .deb `just deb` built —
# never a stale one from an earlier version.
deb_version := `grep -m1 '^version' Cargo.toml | cut -d'"' -f2`

# Install the built .deb (task 139); needs root.
deb-install:
	@sudo dpkg -i dist/provoli_{{deb_version}}_amd64.deb

# Statically resolve the built .deb's Depends against each target
# distro's package index (task 225) — the static half of the .deb's
# install testing, no container needed. Prints one line per dependency
# and exits non-zero naming every distro + package that fails. Needs
# network. Usage: just deb-deps [suite...]  (suites default: noble resolute)
# Caveat: shlibs-derived pins are build-machine-calibrated — a locally
# built .deb pins its build host's era (e.g. libc6 >= 2.43 on this
# resolute host); released debs are built on noble CI, so they carry
# noble-era pins. A TOO-OLD on the local libc6 pin is expected noise.
deb-deps *suites:
	@sh scripts/check-deb-deps.sh dist/provoli_{{deb_version}}_amd64.deb {{suites}}

# Install-test the built .deb in docker, the way a user would (task
# 226): for each target image the script installs the .deb with apt
# in a container, verifies the installed state (dpkg, file layout,
# ldd, desktop entry, modes), and purges it — the dynamic half of
# the install testing; `deb-deps` is the static half. Needs docker
# + network. Usage: just deb-test [image...]
# (images default: ubuntu:24.04 ubuntu:26.04)
deb-test *images:
	@sh scripts/test-deb.sh dist/provoli_{{deb_version}}_amd64.deb {{images}}

# Capture the screen via the xdg portal (cosmic-screenshot names the file
# itself); report exactly the png this invocation created, never a
# concurrently written one. Falls back: `grim /tmp/opencode/shots/x.png`
# on machines without the portal.
shot:
	@mkdir -p /tmp/opencode/shots
	@touch /tmp/opencode/shots/.marker
	@cosmic-screenshot --interactive=false --notify=false --save-dir /tmp/opencode/shots >/dev/null
	@found=$(find /tmp/opencode/shots -maxdepth 1 -name '*.png' -newer /tmp/opencode/shots/.marker -print -quit); rm -f /tmp/opencode/shots/.marker; [ -n "$found" ] || { echo "screenshot failed: no new png in /tmp/opencode/shots" >&2; exit 1; }; echo "$found"

# Build, launch, capture, kill. The pid must go through a file: each recipe
# line runs in its own shell, so shell variables do not survive across lines.
# On success the only output is the screenshot path; cargo's output goes to
# /tmp/opencode/visual.log and is printed only on a failed build. The window
# is waited for by polling the app log (iced_winit logs "Window attributes"
# when it creates the window) rather than a blind sleep; the recipe aborts if
# the app dies before its window appears, and proceeds after a timeout so a
# slow first launch is still captured. The kill is guarded against a stale
# pid file: the pid is only killed if /proc/$pid/comm still says "provoli".
# (Comments live above the recipe because just echoes recipe-internal ones.)
visual:
	@cargo build >/tmp/opencode/visual.log 2>&1 || { cat /tmp/opencode/visual.log >&2; exit 1; }
	@rm -f /tmp/opencode/provoli.out
	@./target/debug/provoli >/tmp/opencode/provoli.out 2>&1 & echo $! > /tmp/opencode/provoli.pid
	@for i in $(seq 1 60); do grep -q 'Window attributes' /tmp/opencode/provoli.out 2>/dev/null && break; kill -0 $(cat /tmp/opencode/provoli.pid) 2>/dev/null || { echo "provoli exited before its window appeared; last log lines:" >&2; tail -5 /tmp/opencode/provoli.out >&2; rm -f /tmp/opencode/provoli.pid; exit 1; }; sleep 0.25; done
	@sleep 1
	@just shot
	@pid=$(cat /tmp/opencode/provoli.pid 2>/dev/null); if [ -n "$pid" ] && [ "$(cat /proc/$pid/comm 2>/dev/null)" = "provoli" ]; then kill "$pid" 2>/dev/null; fi; rm -f /tmp/opencode/provoli.pid

review-context:
    @echo "=== STATUS ==="
    @git status --short
    @echo "=== TASK ==="
    @cat tasks/doing/*.md
    @echo "=== DIFF ==="
    @git diff HEAD
