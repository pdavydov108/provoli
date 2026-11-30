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

task-start id:
	@test -z "$(ls tasks/doing)" || (echo "already doing: $(ls tasks/doing)"; exit 1)
	@test -f tasks/backlog/{{id}}.md || (echo "task {{id}}.md does not exist"; exit 1)
	git mv tasks/backlog/{{id}}.md tasks/doing/

task-done:
	@n=$(ls tasks/doing/*.md 2>/dev/null | wc -l); [ "$n" -eq 1 ] || { echo "expected exactly one task in tasks/doing/ (found $n)"; exit 1; }
	just check
	git mv tasks/doing/*.md tasks/done/

task-block reason:
	@n=$(ls tasks/doing/*.md 2>/dev/null | wc -l); [ "$n" -eq 1 ] || { echo "expected exactly one task in tasks/doing/ (found $n)"; exit 1; }
	echo "\n## Blocked\n{{reason}}" >> tasks/doing/*.md
	git mv tasks/doing/*.md tasks/blocked/

# Capture the screen via the xdg portal (cosmic-screenshot names the file
# itself; print the newest one). Falls back: `grim /tmp/opencode/shots/x.png`
# on machines without the portal.
shot:
	@mkdir -p /tmp/opencode/shots
	@cosmic-screenshot --interactive=false --notify=false --save-dir /tmp/opencode/shots >/dev/null
	@ls -t /tmp/opencode/shots/*.png | head -1

# Build, launch, capture, kill. The pid must go through a file: each recipe
# line runs in its own shell, so shell variables do not survive across lines.
visual:
	@cargo build
	@./target/debug/provoli >/dev/null 2>&1 & echo $! > /tmp/opencode/provoli.pid
	@sleep 2
	@just shot
	@kill $(cat /tmp/opencode/provoli.pid) 2>/dev/null; rm -f /tmp/opencode/provoli.pid
