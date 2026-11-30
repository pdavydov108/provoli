1. Run `just check`. If red, fix it first. Do not call the reviewer on a red build.
2. Invoke the @Reviewer subagent.
3. Append its output to the task file under "## Review (round N)".
4. If CHANGES_REQUIRED: fix only the BLOCKING items, then repeat from step 1.
5. Stop after 2 review rounds. If still CHANGES_REQUIRED, run `just task-block "review not passing"` and stop.
6. If APPROVE: if NITS is empty, skip to step 7. Otherwise create
   tasks/backlog/<next>.md from TEMPLATE.md (Goal/In scope = the NITS,
   Context references the current task), where <next> is one past the
   highest NNN in tasks/ (check backlog, doing, done, and blocked —
   ids are never reused).
7. Run `just task-done`.
