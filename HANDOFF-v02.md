# Handoff: altshim v0.2 — distribution & updates

**For:** the coder executing the v0.2 plan.
**Date:** 2026-12-30
**Repo:** `/home/lynx/Projects/AltShim` (renamed from AltWin), GitHub:
`iBlazeX/AltShim`. Branch for this work: **`2026-12-30-altshim-v02`** (cut
from master; never work on master directly — PR at the end, like v1).

## Read first

1. `docs/superpowers/plans/2026-12-30-altshim-v02.md` — authoritative, 6 tasks.
2. `docs/design.md` — v1 spec; still the tie-breaker. §2/§3 get amended by
   Task 1 (single-binary, approved by owner 2026-12-30).
3. `.superpowers/sdd/2026-12-27-altshim-v1/progress.md` — v1 ledger; the
   "Final review" + "CI" entries list the deferred minors and the
   llvm-mingw aarch64 recipe you need for Task 5.
4. `HANDOFF.md` — v1 handoff; the Toolchain and WSL watch-out sections still
   apply verbatim.

## State

- v1 is DONE and released: v0.1.0 at
  https://github.com/iBlazeX/AltShim/releases/tag/v0.1.0 (x64 exes, verified
  live on WINDOWS-FIRE). CI green (linux + windows-latest), PR #1 merged to
  master. 8 deferred minors are listed in the v1 ledger — Task 3 of v0.2
  burns down the four real ones.
- Known gap motivating Task 2: `apply()` only copies the stub for NEW shims
  (`apply.rs` line 44); existing copies never refresh. Task 2 fixes this.
- VM toolchain: Rust 1.101.0 at `~/.cargo/bin` (export PATH). WINDOWS-FIRE:
  reachable via Hermes remote terminal (device="user"), gh authenticated
  there, no native Windows Rust — use CI's windows-latest for native runs
  and WINDOWS-FIRE for WSL-dependent/live checks (v1 pattern worked well).

## Rules (same as v1)

- Strict TDD, task-by-task, ledger every task and every deviation as
  `Ruling:` in a new workspace (`.superpowers/sdd/2026-12-30-altshim-v02/`,
  run the sdd-workspace script first).
- Never edit PATH silently; never mutate user config silently; fail loud
  (six-line message shape) on unmapped surfaces.
- `wsl.exe --exec` only, never default `wsl <cmd>` mode.
- Windows-only behavior must be proven on a Windows host (CI runner or
  WINDOWS-FIRE) — a green Linux suite proves nothing about `#[cfg(windows)]`
  paths. (v1 lesson: three "green" fix-pass tests had never executed.)

## Done when

All 6 tasks ledgered complete; v0.1.0→v0.2.0 upgrade path proven live on
WINDOWS-FIRE (old two-exe layout upgrades via `scan --apply`); release
workflow publishes `altshim-x64.exe` + `altshim-arm64.exe` on tag `v0.2.0`;
PR merged to master.
