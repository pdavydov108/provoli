1. Run `just check`. If red, fix it first. Do not call the reviewer on a red build.
2. Invoke the @reviewer subagent.
3. Append its output to the task file under "## Review (round N)".
4. If CHANGES_REQUIRED: fix only the BLOCKING items, then repeat from step 1.
5. Stop after 2 review rounds. If still CHANGES_REQUIRED, run `just task-block "review not passing"` and stop.
6. If APPROVE: copy NITS into tasks/backlog/proposed-nits-<id>.md, then run `just task-done`.
