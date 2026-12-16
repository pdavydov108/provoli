# Toolchain
 
Use only the commands in this file. If you need something not listed here, ask.

# Versions (pinned — do not change)
- Rust stable toolchain
- Task runner: `just`
- Extra cargo tools: `cargo-nextest`, `cargo-llvm-cov` (coverage)

# Commands
 
| Goal | Command | Notes |
|---|---|---|
| Fast compile check | `cargo check --workspace` | Run after every edit |
| Build | `cargo build` | |
| All tests | `cargo test` | Run all tests |
| One test | `cargo nextest run -p <crate> <test_name>` | |
| Lint | `cargo clippy` | clippy |
| Format | `cargo fmt` | Run before finishing |
| Coverage (local) | `just coverage` | cargo-llvm-cov summary; one-time setup in the justfile's comment |
| **Everything** | `just check` | fmt-check + lint + test. Must pass before task-done |
 
Task commands: `just task-start <id>`, `just task-done`, `just task-block "<reason>"`.
# Agent tools available

- rust-analyzer (MCP): use symbols and references to find code before reading whole files.
- LSP diagnostics: shown automatically after edits. Fix them before running tests.
- rust-docs (MCP): look up crate APIs. Do not guess function signatures.
- rtk: shell output is compressed automatically. If output looks cut or unclear, rerun with rtk bypass <command> to see it raw.

# Reading errors

- Read the first compiler error only. Later errors are often caused by it.
- For test failures, run just the failing test to get full output.
- Clippy suggestions: apply them unless they conflict with rules.md.

# Do not

- Do not run cargo update (changes Cargo.lock for everything).
- Do not run cargo install or change global tools.
- Do not use --release unless the task is about performance.
- Do not pass --no-verify, --allow-dirty, or disable lints to get green.
- Do not run cargo clean unless asked (slow full rebuild).

# What "green" means

just check exits 0. That means:
- cargo fmt --check clean
- cargo clippy --workspace --all-targets -- -D warnings clean (warnings are errors)
- all tests pass, none skipped or ignored by you

# Troubleshooting
 
| Symptom | Fix |
|---|---|
| rust-analyzer tools return nothing | Index still loading; run `cargo check` and retry once |
| "linker not found" / env errors | Stop and report; do not try to install things |
| Test is flaky | Run it 3 times; if it fails sometimes, write it in task Notes, don't ignore it |

