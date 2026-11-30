# NNN – <Short imperative title>

<!--
Copy to tasks/backlog/NNN-short-name.md and fill in. Delete these comments.
Keep the whole file under ~60 lines. If it's longer, split the task.
General rules live in docs/agent/rules.md — link, don't repeat.
-->

milestone: M1
depends: none            <!-- e.g. 002, 004 — must be in tasks/done/ before start -->
size: S                  <!-- S = one sitting, M = a few sessions. L = split it -->

## Goal
<!-- 1–3 sentences: what changes for the user/code when this is done, and why. -->

## In scope
<!-- Exact files/modules the agent may touch. Be specific. -->
- `crates/<crate>/src/<file>.rs`
- tests in `crates/<crate>/tests/`

## Out of scope
<!-- What NOT to do, even if it looks related. The most important section. -->
- No changes to public APIs of other crates
- No new dependencies
- No refactoring of unrelated code

## Acceptance
<!-- Each item checkable by running something or reading one thing. -->
- [ ] `just check` passes
- [ ] `<function>` returns `<expected>` for `<input>` (test: `<test_name>`)
- [ ] Error case: `<bad input>` returns `<ErrorVariant>`, no panic

## Context
<!-- Optional. Pointers only, not copies. -->
- Design: architecture.md → "<section>"
- Related: task NNN, decisions.md (YYYY-MM-DD)
- Example input: `<path to fixture or a 2–3 line sample>`

---
<!-- Everything below is written by the agent. -->

## Plan
<!-- Agent: 3–6 bullet steps before coding. Wait for approval if run via /next. -->

## Notes
<!-- Agent: questions, surprises, out-of-scope things found (also file them in backlog/). -->

## Review (round 1)
<!-- Reviewer output pasted here by /wrap. Add round 2 below if needed. Max 2. -->

## Done summary
<!-- Agent, on task-done: 2–4 lines. What changed, files touched, anything left for later. -->
