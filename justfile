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
	@test -f tasks/backlog/{{id}}*.md || (echo "task {{id}}.md does not exist"; exit 1)
	git mv tasks/backlog/{{id}}*.md tasks/doing/

task-done:
	@test -f tasks/doing/*.md || (echo "no current task"; exit 1)
	just check
	git mv tasks/doing/*.md tasks/done/

task-block reason:
	@test -f tasks/doing/*.md || (echo "no current task"; exit 1)
	echo "\n## Blocked\n{{reason}}" >> tasks/doing/*.md
	git mv tasks/doing/*.md tasks/blocked/
