# Progress

## 2026-11-30 — task 001: Scaffold iced app
- Replaced hello-world with `iced::application(|| (), (), view).title("Provoli")`, empty `Column` frame.
- Added `tracing-subscriber` (user-approved scope exception; logged in decisions.md).
- Verified live: window attributes `title: "Provoli"`, `INFO provoli: provoli started` on stdout, `just check` green.
- Note: 0.14 uses the builder API (`iced::application(boot, update, view)`), not the old `Application` trait.
- Note: `cargo build` needed separately — `just check` does not build the executable.
