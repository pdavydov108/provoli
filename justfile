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
