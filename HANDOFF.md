# Handoff: altshim v1 — execute the implementation plan

**For:** whoever builds this (human or agent).
**Date:** 2026-12-27
**Repo:** `/home/lynx/Projects/AltShim` (formerly `AltWin`; GitHub: iBlazeX/AltShim), branch **`2026-12-27-altshim-v1`**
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
- **State:** Task 1 (workspace scaffold) is COMMITTED (`5de74ec`) and
  builds/tests green on Linux — verify it against the Task 1 brief, then
  continue from Task 2. Nothing else exists; no test files, no half-done
  work. One compiler warning (`unused_dependencies` in altshim-shimhost)
  resolves itself in Task 5 when the dep gets used.

## Toolchain (verified 2026-12-27)

- **VM / Linux build host:** Rust 1.101.0 at `~/.cargo/bin` (**not on
  PATH** — `export PATH="$HOME/.cargo/bin:$PATH"`). **The owner approved
  building on the VM, with output targeting Windows PCs.**
- **WINDOWS-FIRE, Windows-native:** no Rust. Reachable from a Hermes
  session via the remote terminal (`device="user"`, Git Bash at
  `D:\Program Files\Git\bin\bash.exe`).
- **WINDOWS-FIRE, WSL Debian:** rustc/cargo **1.100.1** at
  `~/.cargo/bin`, on PATH only in interactive shells (`bash -lc` won't
  find it). Linux-native — `#[cfg(windows)]` tests will NOT run there.
- **Windows-gated tests (Tasks 5–8, 12):** cross-compile on the VM to
  `x86_64-pc-windows-gnu` (`rustup target add x86_64-pc-windows-gnu` +
  `apt install mingw-w64` on the VM), transfer the test executables to
  WINDOWS-FIRE (small files; base64 over the remote terminal works), and
  run them there as native Windows processes. Tests that call `wsl.exe`
  only ever run on WINDOWS-FIRE. Static-link the gnu builds
  (`-C target-feature=+crt-static`) so the test exes are self-contained.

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
