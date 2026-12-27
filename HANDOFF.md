# Handoff: altshim v1 — execute the implementation plan

**For:** whoever builds this (human or agent).
**Date:** 2026-12-27
**Repo:** `/home/lynx/Projects/AltWin`, branch **`2026-12-27-altshim-v1`**
(never work on main; branch already cut from docs commit `41ffceb`).

## Read these first (in order)

1. `docs/superpowers/plans/2026-12-27-altshim-v1.md` — the 12-task TDD
   plan. Authoritative. Follow it exactly; every step has a checkable
   result. If executing as a superpowers agent, use
   `superpowers:executing-plans` + `superpowers:test-driven-development`
   (plan workspace + progress ledger already initialized at
   `.superpowers/sdd/2026-12-27-altshim-v1/`).
2. `docs/design.md` — approved spec. Global Constraints and Review Focus
   in the plan are copied from it; treat the spec as the tie-breaker when
   plan and code disagree.
3. `IDEA.md` — concept + "Research findings" section (empirical test data
   you will need for Tasks 5–8: WSL quirks, CreateProcess matrix, bun/uv
   flag surfaces).

## State right now

- **Done:** docs committed (`41ffceb`); git repo + branch; plan workspace
  and ledger written; pre-flight interface scan done (no conflicts).
- **Task 1 files are written but UNCOMMITTED** (workspace scaffold:
  `Cargo.toml`, `rust-toolchain.toml`, `crates/{altshim-common,altshim-shimhost,altshim}`).
  Workspace builds and tests clean on Linux. There is one compiler
  warning to resolve in Task 5 (`unused_dependencies` in
  altshim-shimhost — the dep gets used then). Verify against the Task 1
  brief, commit per plan, continue. Rewriting is fine too.
- **Toolchain:** Rust 1.101.0 installed on the Linux build host at
  `~/.cargo/bin` (not on PATH — `export PATH="$HOME/.cargo/bin:$PATH"`).
- **Windows machine (WINDOWS-FIRE)** is reachable from this session via
  the remote terminal (`device="user"`, Git Bash at
  `D:\Program Files\Git\bin\bash.exe`). **No Rust installed there.**
  Tasks 5–8 and 12 carry `#[cfg(windows)]` tests that must run on a
  Windows host. When you reach Task 5, ask the owner whether to install
  rustup on WINDOWS-FIRE, then mirror the (small) workspace over and run
  the Windows-gated tests per task. WSL there: WSL 3.0.5.0, Debian
  default — same build the research tested.

## Locked decisions (do not reopen)

- Rust; three-crate workspace (`altshim` CLI, `altshim-shimhost`
  interpreter binary, `altshim-common` schemas).
- Shim dir + config `%LOCALAPPDATA%\altshim\`; overrides
  `~/.altshim/overrides/`; stub never calls the CLI.
- **Targets are user-choosable** — tables are per (from → target) pair;
  bun/uv pairs ship first (15 pair tables in Task 4); route choice =
  config pin → `--to` → auto-route single candidate → ask.
- Fail loud on unmapped verb/flag (six-line message, exit 2); WSL shims
  always `wsl.exe --exec` + `--cd`; js+python domains default-on, wsl
  opt-in; divergence notices print once per tool version.
- CLI name: `altshim`; subcommands `scan` (dry-run default, `--apply`),
  `status`, `remove`, `enable|disable <domain>`.

## Watch-outs (from live testing, all documented in IDEA.md research)

- WSL default `wsl <cmd>` mode re-quotes argv and eats backslashes —
  `--exec` only, always.
- Ctrl+C through pipes never reaches WSL processes (WSL#42362, open in
  3.0.5.0) — document, don't try to fix.
- `virtualenv -c` = `--copies` vs `uv venv -c` = `--clear` — expand
  shorthands in tables, never pass blindly.
- CreateProcess can't exec `.cmd` at all (even explicit) — this is why
  the stub is an `.exe`; the Task 12 matrix pins it as regression tests.

## Done when

All 12 tasks complete in the ledger with green suites; Task 12's
CreateProcess matrix passes on WINDOWS-FIRE; release builds for
`x86_64-pc-windows-gnu` + `aarch64-pc-windows-gnu` succeed; rulings and
deferred minors listed in the final summary.
