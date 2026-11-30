# Progress

## 2026-11-30 — task 002: Split layout (menu bar + panes)
- `src/ui/mod.rs`: `App` state + `view()` — menu bar on top, left/main panes 1:3 (`FillPortion`), placeholder backgrounds via `container::Style`.
- `src/main.rs` now only wires the iced app.
- 0.14 API gotchas logged in task Notes (no `Percentage`, no `container()` fn, no widget `.background()`, `Element` has no default Theme/Renderer).
- View tree test deferred to task 023 (`tester` feature); smoke test added for now.

## 2026-11-30 — task 001: Scaffold iced app
- Replaced hello-world with `iced::application(|| (), (), view).title("Provoli")`, empty `Column` frame.
- Added `tracing-subscriber` (user-approved scope exception; logged in decisions.md).
- Verified live: window attributes `title: "Provoli"`, `INFO provoli: provoli started` on stdout, `just check` green.
- Note: 0.14 uses the builder API (`iced::application(boot, update, view)`), not the old `Application` trait.
- Note: `cargo build` needed separately — `just check` does not build the executable.
