---
type: idea
created: 2026-12-26
status: researched
---

# Software Alternatives Manager

A program that handles software alternatives automatically: if a preferred
implementation is installed, everything that expects the common/legacy tool
name routes to it transparently.

## The two itches that started it

1. **Alternative-aware shims** — if `bun` is installed, don't require
   `npm`/`pnpm`. Apps and built-in scripts that hardcode `npm ...` should
   still work because the tool intercepts the command name and forwards to
   the installed alternative (with flag translation where CLIs differ).
2. **WSL ↔ Windows unification** — compilers/toolchains living in WSL
   callable from Windows as if native (per-tool `.exe` shims + path
   translation), without manual per-tool setup.

## Core mechanism (one idea, both features)

A shim directory placed early on `PATH`. The tool (a) detects what is
installed, (b) generates shims for the "missing" command names,
(c) translates flags/paths where the CLIs differ, (d) fails loudly when a
flag has no equivalent — never silently mangles a build.

## Scope

- Intended as a general tool for other people, not just the user's machines.
- Same pattern covers many domains: JS package managers (npm/pnpm/yarn/bun),
  pip ↔ uv, gcc ↔ clang, make ↔ just, docker ↔ podman, virtualenv ↔ uv,
  WSL toolchains, ssh → WSL ssh-agent, etc.
- **Locked v1 domains (user decision, 2026-12-26):** JS package managers
  (npm/pnpm/yarn → bun), Python tooling (pip/virtualenv → uv), and WSL
  toolchains on Windows. Everything else (gcc ↔ clang, make ↔ just,
  docker ↔ podman, etc.) waits until those three are solid.

## Prior art (checked 2026-12-26)

- **aubeshim** — PATH shims routing npm/pnpm/yarn/bun to one tool; JS-only.
- **bun-node shims** — npm/npx/yarn shims spoofing bun; single domain, manual.
- **pnpm `shim` (v12, added 2026)** — project-aware real-executable shims:
  `pnpm shim add yarn` links yarn/npm/bun/npx bins and provisions that
  version on demand; refuses bin conflicts (`ERR_PNPM_SHIM_BIN_CONFLICT`);
  `pnpm shim add rust` covers a Rust toolchain's bins. **Version routing of
  the same tool, not cross-CLI translation** — but it validates the .exe
  shim technique (pnpm 12.3+ writes native `<name>.exe` shims on Windows)
  and shows big incumbents are building shim primitives (found 2026-12-27).
- **ni / @antfu/ni** — cross-PM command normalizer (user-invoked wrapper:
  `ni add x` picks the project's PM); not a PATH shim, no translation of
  hardcoded legacy command names, JS-only.
- **mise / asdf** — shims for *versions* of the *same* tool; no CLI
  translation between different tools; shaky Windows support.
- **nvm-windows** — package-manager shims for its own workflows only.
- **wslshim** — tiny exe running a WSL command by its own name; no path
  translation, detection, or automation.
- **Debian update-alternatives** — Linux-only registry; no flag translation.

**Open space nobody owns:** automatic detection + shim generation + flag/path
translation + cross-domain coverage, unified in one tool.

## Known hard part

Shim generation is the easy ~20%. The long tail is semantic translation:
mapping flags that differ (e.g. `npm install --save-dev` → `bun install
--dev`) and failing transparently when there is no equivalent.

## Decisions

- **Windows shim tech: tiny compiled `.exe` stub** (user picked, 2026-12-26,
  after tradeoff review). One binary reading its own filename + sidecar
  config; copies/hardlinks named `npm.exe`, `gcc.exe`, etc. Reason: shims are
  invoked by other programs, and `.cmd` shims fail under bare-name
  CreateProcess resolution — exactly the automation cases this tool targets.
  Accepted caveats: SmartScreen/AV friction for unsigned exes (polish later:
  signing), owning a build toolchain (x64 + arm64), stub not human-editable
  (add `--verbose`). Optional extension-less copies for Git Bash.
- **Detection: install-time hooks + manual `scan` command** (user decision,
  2026-12-26).
- **Mapping tables: shipped in the app** (user call, 2026-12-26). Updates ride
  app releases; user-override directory (e.g. `~/.altshim/overrides/`) so a
  mapping fix doesn't wait on a release. Nothing remote in v1.

## Decision: CLI name and UX (2026-12-27)

- **Name: `altshim`** (user pick). Unique on PATH, no collision risk, and
  matches the already-locked `~/.altshim/overrides/` directory.
- Proposed UX (first cut, refine in design doc):
  - `altshim scan` — detect installed tools; dry-run by default, prints
    shims it would create and any conflicts; `--apply` writes them.
  - `altshim status` — table of shim → target tool + version, and what
    each shim shadows on PATH.
  - `altshim remove <name>`; `altshim enable|disable <domain>`
    (js / python / wsl).
  - Every shim accepts `--verbose` to show exactly what it forwarded
    (locked caveat from the .exe-stub decision).

## Research findings (2026-12-27, researcher)

Doc research + live empirical tests on the user's machine (Win11 26340, WSL
3.0.5.0 / Debian, bun 1.4.4, uv 0.13.7, Python 3.14).

### 1. Flag translation — scope shrunk for JS, shifted for Python

**Key discovery:** Bun natively translates npm/Yarn/pnpm flags on
`bun install/add/remove/update/ci` (official table in Bun docs). Unknown
flags are a hard error. → The JS shims mostly map **command names**; flags
pass through verbatim. The Python side (`pip → uv pip`) needs real flag
vetting because uv is drop-in only for "common workflows".

Candidate command maps (v1):

- npm→bun: `install`→`install`/`add`, `ci`→`ci`, `uninstall`→`remove`,
  `update`→`update`, `run x`→`run x` (beware builtin-name precedence),
  `test`→`run test`, `exec`→`x`, `npx`→`bunx`, `ls`→`pm ls`,
  `cache clean`→`pm cache rm`, `outdated`/`link`/`publish`/`audit`→same.
  **No equivalent (fail loudly):** `config`, `token`, `team`, `org`,
  `access`, `dist-tag`, `deprecate`, `view`→`info` (partial).
- pnpm→bun: `add`/`remove`/`update`→same, `dlx`→`bunx`,
  `--filter`→`--filter`, `store`→none. yarn→bun: `global add`→`add -g`,
  `dlx`→`bunx`.
- pip→uv: uniform prefix `pip X` → `uv pip X` (install/uninstall/freeze/
  list/show/check/compile/sync all exist). Documented divergences (uv
  compatibility page): pip.conf/`PIP_INDEX_URL` not read; multi-index
  strategy differs (first-index vs pip's combined set); PEP 517 build
  isolation on by default; `uv pip list` prints PEP-503-normalized names
  (parsers of `pip list` output can break).
- virtualenv/venv→`uv venv`: `[path]`, `-p/--python`, `--system-site-packages`
  (caveat: uv's own commands still ignore system site packages), `--clear`,
  `--prompt`, `--seed` all exist. **Collision found:** virtualenv `-c` =
  `--copies`, `uv venv -c` = `--clear` → shorthands must be expanded and
  translated, never passed blindly. No uv equivalent (fail loudly):
  `--copies`, `--symlink-app-data`, `--no-download`, `--activators`,
  `--setuptools/--wheel/--pip` pins. `python -m venv` is a different shim
  shape (goes through `python`), noted as out of v1 name-shim scope.

Semantic divergences that survive any flag mapping and must be surfaced
(≠ silently accepted): **bun doesn't run dependency lifecycle scripts
unless `trustedDependencies`** (the biggest silent behavior change),
`package-lock.json` only migrates in memory (commit `bun.lock`),
`--production` implies `--frozen-lockfile`, `.npmrc` is read but bunfig.toml
is native.

### 2. WSL interop — empirically verified (WSL 3.0.5.0)

- **Invocation:** default `wsl <cmd>` joins argv into a shell command line
  with conditional re-quoting — backslashes in space-free args get eaten
  (`wsl echo "a\a"` → `aa`; microsoft/WSL#11635 reproduced).
  `wsl --exec <bin> <args>` preserves argv exactly (verified). **The shim
  must use `--exec`.**
- **Exit codes pass through** (tested rc 3 and 7 via `-e` and `--exec`).
- **Signals do not:** with stdin as a pipe, CTRL_C_EVENT/CTRL_BREAK_EVENT
  are never delivered as SIGINT (CTRL_BREAK → wsl.exe exits `0xC000013A`,
  child gets SIGHUP or nothing; CTRL_C → child keeps running; verified in
  Python harness; microsoft/WSL#42362, still open in 3.0.5.0). Only
  console stdin delivers ^C. Consequence: long-running WSL tools behind a
  shim can't be interrupted gracefully from automation — document it.
- **Cost:** warm invocation ≈ 390 ms (5× measured on this machine);
  ≈ 4.6 s after `wsl --terminate` (VM boot). Fine for builds, visible in
  tight loops; report in `status`.
- **Paths:** `wsl --cd C:/...` lands in `/mnt/c/...`; a UNC `--cd` prints
  "Failed to translate" on stderr and **falls back to $HOME**; missing
  paths give a clean typed error (`Wsl/ERROR_PATH_NOT_FOUND`, non-zero).
  `wslpath` works both directions; linux→win yields
  `\\wsl.localhost\<distro>\...`. Mount root is configurable
  (`wsl.conf [automount] root`) — never hardcode `/mnt/c`; translate via
  rules or a `wslpath` call.
- **Encoding:** `wsl -l/--terminate` etc. print UTF-16LE; `-e` output is
  raw bytes. Parse differently per mode.
- 9P cross-filesystem I/O is slow: linux tool + project on `/mnt/c` is a
  known anti-pattern (MS docs); optional future UX: warn when the shim's
  cwd is on `/mnt/c`.

### 3. Shim mechanics — CreateProcess matrix verified live

| Launch context | bare name, only `x.cmd` | explicit `x.cmd` | bare name, `x.exe` |
| --- | --- | --- | --- |
| CreateProcess (`shell=False`) | **FAIL** (WinError 2) | **FAIL** (can't exec .cmd at all) | works (appends .exe) |
| cmd.exe | works (PATHEXT) | works | works |
| PowerShell | works (PATHEXT) | works | works |

Confirms the locked `.exe`-stub decision with data: `.cmd` shims fail in
automation contexts, and CreateProcess won't even run an explicitly named
`.cmd`. Prior art matches: mise ships `mise-shim.exe` copies
(`windows_shim_mode`, default "exe"), Volta duplicates `volta-shim.exe`
per tool name; corepack on Windows degrades to PowerShell `$PROFILE`
functions (weaker). Misc: argv0 comes from the stub's own filename
(mise/Volta pattern); mise's WSL gap — `exe` mode writes only `<tool>.exe`,
invisible to bare `<tool>` in WSL, its "file" mode adds extensionless bash
scripts that detect WSL and remove their own dir from PATH (our optional
Git Bash/WSL copies idea is the same shape); very long PATH breaks
cmd.exe (mise troubleshooting) — keep one compact shim dir.

### 4. Failure-transparency patterns (what to copy)

- **Bun:** unknown flag = hard error, so typos never pass silently — the
  bar to match.
- **Corepack:** "This project is configured to use <pkgmgr>" — loud,
  names the conflict; but its auto-set of `packageManager` in
  package.json is the anti-pattern to avoid (never mutate silently).
- **mise:** actionable errors that name the fix command.
- Proposed shim failure message shape: shim name → target tool+version →
  what was asked → why it failed → the exact native command to run
  instead; non-zero exit.

### 5. Collision / precedence rules (proposals for design doc)

1. Never generate a shim for a name that already resolves elsewhere on
   PATH unless the user opts in; `scan` reports conflicts instead.
2. On unresolved mapping, fall through to the next PATH entry with the
   same name (mise pattern) rather than hard-fail; strict mode opt-out.
   Known trap (mise docs): silent fallback can run an unrelated system
   binary (e.g. `python3` on Debian).
3. Remove the shim dir from the child PATH to prevent recursion/shadowing
   (Volta#492 pattern).
4. `status` lists every shim and what it shadows; `scan` re-checks after
   installs.
5. WSL interplay: Windows PATH is appended into WSL by default, so Windows
   shims are visible there as `.exe`; document
   `[interop] appendWindowsPath=false` for users who want separation.

### Research sources

Bun docs pm/cli/install (official npm/yarn/pnpm flag table); uv docs
pip/compatibility + reference/cli (venv flags); MS Learn wsl-interop +
basic-commands; microsoft/WSL#11635 (quoting), #42362 (signals, open PR
#42364); mise docs dev-tools/shims + troubleshooting; corepack README +
#157; Volta#492, #1473. Empirical: probe harness on user machine
(CreateProcess matrix via Python subprocess, wsl timing/paths/signals,
bun flag pass-through, uv venv `-c`).
