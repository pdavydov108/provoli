# Coding Rules

Read this before writing or changing code. If a rule conflicts with the task file, stop and ask.

## Priorities (higher wins when they conflict)

1. **Correct** — code does what the task's Acceptance section says.
2. **Green** — as stated in toolchain.md.
3. **In scope** — only touch what the task allows.
4. **Small diff** — fewest lines changed that achieve 1–3.
5. **Readable** — clear names, simple control flow.
6. **Fast** — optimize only when the task asks for it.

## Hard rules (never break)

- Never edit files outside the task's "In scope" list. Need to? Write it under "Notes" in the task file and stop.
- Never delete, skip, or `#[ignore]` a test to make the build pass.
- Never add a dependency without logging it in `memory/decisions.md` (crate, why).
- Never use `unsafe` unless the task says so.
- Never commit secrets, tokens, or absolute paths from your machine.
- Never claim something works without running `just check`.

## Rust style

- Edition 2024
- No `unwrap()` / `expect()` outside tests and `main`. Use `?`.
- Errors: `thiserror` in library crates, `anyhow` only in binaries.
- Prefer `&str` / `&[T]` in function arguments over `String` / `Vec<T>`.
- No `clone()` just to satisfy the borrow checker; rethink ownership first. If you must, add a short comment why.
- Public items get a `///` doc comment with one sentence.
- Keep functions under ~50 lines. Split when longer.
- Use `tracing` for logs, never `println!` in library code.
- Module layout follows `docs/agents/architecture.md`. If you want to add a new module, ask first. If confirmed, add it to architecture.md file.

## Tests

- Every new public function gets at least one test.
- Bug fix = first write a failing test, then fix.
- Unit tests in the same file (`#[cfg(test)] mod tests`); integration tests in `tests/`.
- Test names describe behavior: `parses_empty_input_as_none`, not `test1`.
- User interface gets tests as well.

## Workflow

1. Read the task file. Restate the goal in one sentence.
2. Find relevant code (symbols / references tools first, grep second, whole-file reads last).
3. Make the smallest change, then run `just check`.
4. If it fails: read the first error only, fix it, rerun. Max 5 attempts, then stop and write what you tried in the task "Notes".
5. For tasks that change the UI: after just check is green, run just visual, read the printed screenshot, verify the Acceptance UI items against it, and record the file name in the task's Notes. Screenshots supplement tests — they never replace just check.
6. When green: update task status, append to `memory/progress.md`. The task's "Done summary" is written after the review (`/wrap`) approves, not before it.
7. After the review approves and `just task-done` moves the task to `tasks/done/`, commit it: `git add` only the task's files — plus the `Cargo.toml` version line and the `Cargo.lock` version entry that `just task-done` bumped and re-synced (see Versioning) — then `git commit -m "NNN: <title>"` — one commit per task, `NNN` the task number, title lowercase to match history. Leave unrelated working-tree changes out: they belong to their own task or a separate `chore:` commit.

## Versioning (task 146)

Cargo.toml's version is the .deb's version (scripts/make-deb.sh), so
it bumps on every close — each .deb uniquely versioned, dpkg
upgrades always monotonic:

- `just task-done` bumps the **patch** (0.1.0 → 0.1.1); the bumped
  `Cargo.toml` line is committed with the task (step 7).
- Every bump re-syncs `Cargo.lock`'s copy of the version (task 147),
  so the committed tree is never manifest/lock-inconsistent; the
  synced entry is committed with the bump — the task's commit (step
  7) or the milestone's `chore:`.
- `just milestone-done N` bumps the **minor** (0.1.1 → 0.2.0) and
  records the close in `tasks/ROADMAP.md`'s "Closed milestones";
  commit it as a `chore:`.
- The **major** is manual — a release decision, never a script.
- Withdrawn tasks and chore-only commits don't bump: they build no
  .deb.

## When unsure

- Unsure of a crate API: check docs (rust-docs tool) or source in `~/.cargo/registry/src/`. Do not guess.
- Unsure of intent: ask. A question is cheaper than a wrong diff.
- Output looks truncated or missing detail: rerun with `rtk bypass <cmd>`.
