//! provoli's build script (task 153): captures the build facts the
//! About panel shows — the git branch, the commit, a dirty flag, and
//! the build profile — at compile time, and passes them to the code as
//! environment variables (`PROVOLI_GIT_BRANCH`, `PROVOLI_GIT_COMMIT`,
//! `PROVOLI_GIT_DIRTY`, `PROVOLI_PROFILE`).
//!
//! Std only: it shells out to `git` directly. Any git failure — not a
//! repo, git not installed — degrades to "unknown" and never fails the
//! build, so a build from a source outside a repo (a tarball, a vendor
//! tree) still compiles. `cargo run` and the .deb build (task 139)
//! both compile from a git checkout, so both carry real values.

use std::process::Command;

/// The fallback for a fact git could not supply; duplicated from
/// `src/ui/about.rs`'s `UNKNOWN` — a build script is a separate crate
/// and cannot import from `src/`.
const UNKNOWN: &str = "unknown";

fn main() {
    // The profile cargo sets for the build ("debug", "release").
    let profile = std::env::var("PROFILE").unwrap_or_else(|_| UNKNOWN.to_string());
    emit("PROVOLI_PROFILE", &profile);

    // A detached HEAD reads "HEAD" — record what git says (task 153).
    let branch = git(&["rev-parse", "--abbrev-ref", "HEAD"]);
    let commit = git(&["rev-parse", "--short", "HEAD"]);
    // Dirty: uncommitted changes or untracked files at compile time —
    // `git status --porcelain`'s non-empty output. A failed status
    // (no git) reads clean; the commit is "unknown" anyway.
    let dirty = git(&["status", "--porcelain"]).is_some_and(|out| !out.trim().is_empty());
    emit(
        "PROVOLI_GIT_BRANCH",
        &branch.unwrap_or_else(|| UNKNOWN.to_string()),
    );
    emit(
        "PROVOLI_GIT_COMMIT",
        &commit.unwrap_or_else(|| UNKNOWN.to_string()),
    );
    emit("PROVOLI_GIT_DIRTY", if dirty { "true" } else { "false" });
}

/// One `cargo::rustc-env` line.
fn emit(key: &str, value: &str) {
    println!("cargo::rustc-env={key}={value}");
}

/// The command's stdout, trimmed, or `None` when git fails — no repo,
/// no git binary, any error: the build never fails on build info.
fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
