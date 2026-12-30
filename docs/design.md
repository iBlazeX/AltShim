# altshim — Design Doc

**Status:** DRAFT — awaiting user approval (brainstorming HARD-GATE: no build before approval)
**Spec / idea note:** `IDEA.md` in this repo (canonical: `~/LLM_Wiki/Ideas/software-alternatives-manager.md`)
**Date:** 2026-12-27
**Research basis:** "Research findings" section of IDEA.md — doc research + live
empirical tests (CreateProcess matrix, WSL 3.0.5.0 behavior, bun/uv flag surfaces).

## 1. What altshim is

A CLI that detects installed tools and generates PATH shims so commands
expecting a *missing* tool transparently route to an *installed alternative*,
with flag/path translation where CLIs differ — and loud failure where they
don't. v1 domains (locked):

1. JS package managers: `npm`, `pnpm`, `yarn`, `npx` → `bun`
2. Python tooling: `pip` → `uv pip`, `virtualenv` → `uv venv`
3. WSL toolchains callable from Windows (e.g. `gcc`, `make` in Debian WSL)

Non-goals for v1: gcc↔clang / make↔just / docker↔podman domains, remote
mapping updates, code signing, non-Windows platforms (design keeps the door
open: see §8).

## 2. Architecture overview

> **Amended 2026-12-30 (owner-approved):** single binary. One `altshim.exe`
> acts as both CLI and shim interpreter; the separate `altshim-shimhost`
> binary no longer exists.

Two pieces, one repo:

```
altshim/
├── crates/
│   ├── altshim/        # ONE binary: CLI (scan, status, remove, enable/disable)
│   │                   # AND shim interpreter — role picked from own filename
│   └── altshim-common/ # shared config/table schemas
├── mappings/           # shipped mapping tables (TOML), embedded into the CLI
└── docs/
```

- **`altshim` (single binary)** — named `altshim.exe` it runs the CLI:
  detection, writes/deletes shim files, writes the shim config, validates
  mapping tables, prints status. Copied (or renamed) to anything else —
  `npm.exe`, `gcc.exe`, … — the same binary runs in **shim mode**: it reads
  its own filename + one shared config file and does the right thing. It
  never calls back into the CLI (keeps per-invocation cost at ~a few ms).
  Every shim on PATH is a **full copy of the current altshim.exe**, which is
  what makes updates a plain re-copy (see §3).

Shim directory: `%LOCALAPPDATA%\altshim\shims` (one dir, kept compact —
research: very long PATH breaks cmd.exe).
Config: `%LOCALAPPDATA%\altshim\shims.toml`.
User mapping overrides: `~/.altshim/overrides/*.toml` (locked decision).

**Language: Rust** for both crates (proposal — approve with the doc).
Rationale: the stub must be tiny, dependency-light and fast; Rust gives
~200–400 KB stubs and painless x64+arm64 cross-compiles; prior art in this
exact niche (mise, uv, Volta) is Rust. Tradeoff accepted: owning a Rust
toolchain. Alternative considered: Go (faster to write, ~2 MB stubs).

## 3. The shim (single binary, amended 2026-12-30)

Locked decision: compiled `.exe` shim, per-name copies (now full copies of
`altshim.exe` itself — one binary, role by filename). The research matrix
proves why: CreateProcess resolves bare names to `.exe` only and cannot exec
`.cmd` at all, so `.cmd` shims fail in exactly the automation contexts we
target.

Runtime flow:

1. `GetModuleFileName` → own filename → shim name (strip `.exe`).
2. Look up `shims.toml` entry for that name (path next to the shim dir;
   overridable via `ALTSHIM_CONFIG` for tests).
3. Execute per the entry's kind (below). Args after `--verbose` are handled
   by the stub; `--verbose` prints the exact final command line and target,
   then still runs it (never just prints).

Stub kinds:

- **`forward`** — run target exe with argv passthrough (used when the target
  CLI is flag-compatible for this command, e.g. `bun install` family).
- **`mapped`** — command-name/verb remap + optional flag remap before
  running the target. Driven by the mapping table (§4). Used for
  npm/pnpm/yarn/pip/virtualenv names.
- **`wsl`** — run a Linux binary inside WSL (§5).

Guarantees (from research):

- On any unmapped verb/flag: **exit non-zero** with the fail-loud message
  (§6). Never silently drop or reinterpret.
- Unrecognized *shape* (e.g. no config entry): exit non-zero with
  "stale shim — run `altshim scan`".
- The stub removes its own shim directory from the child `PATH` (Volta#492
  pattern) to prevent recursion and self-shadowing.
- Exit code of the target is passed through verbatim (verified for both
  Windows children and `wsl --exec`).

## 4. Mapping tables

**Targets are a user choice, not baked in.** bun/uv are the tables we ship
first, but any installed alternative with a shipped table can be routed to.
Tables are per *direction pair* — one file per (from → target):

```
mappings/
├── npm/{bun,pnpm,yarn}.toml
├── pnpm/{bun,npm,yarn}.toml
├── yarn/{bun,npm,pnpm}.toml
├── pip/{uv}.toml
└── virtualenv/{uv}.toml        # venv.toml reuses virtualenv's
```

TOML, shipped in `mappings/`, embedded into the CLI at build time; user
overrides in `~/.altshim/overrides/<from>/<target>.toml` merge over shipped
tables (user file wins). Nothing remote in v1 (locked). A missing pair
table = loud "no mapping for npm → <target>" with an override-file hint —
users can add pairs without waiting for releases.

Table shape (illustrative, `mappings/npm/bun.toml`):

```toml
[from] name = "npm"
[to]   command = "bun"

[verbs]
install = "install"        # bun also accepts npm flags natively
ci      = "ci"
uninstall = "remove"
update  = "update"
run     = "run"
test    = "run test"       # expands to `bun run test`
exec    = "x"
npx-sub = "bunx"           # npx is its own shim, not a verb here
ls      = "pm ls"

[flags]                      # only where the target does NOT translate natively
# (bun translates npm/pnpm/yarn flags itself — mostly empty for npm→bun)

[no-equivalent]              # fail loudly, with suggestion
verbs = ["config", "token", "team", "org", "access", "dist-tag", "deprecate"]

[divergence-notices]         # printed once per version, ALTSHIM_QUIET=1 silences
notes = [
  "bun skips dependency lifecycle scripts unless trustedDependencies is set",
  "commit bun.lock; package-lock.json is migrated in memory only",
]
```

v1 tables to author (from IDEA.md research, per direction pair): JS
`npm/pnpm/yarn` × `{bun,npm,pnpm,yarn}` minus self (12 pairs), Python
`pip/virtualenv/venv` → `uv` (3 pairs), plus WSL tool tables (`gcc`,
`make`, `python3`, … — generated by `scan` from WSL discovery rather than
hand-written). Pairs with no shipped table are still selectable if the
user provides an override table.

Key researched rules baked into tables:

- **JS:** map *verbs*, pass flags through — bun natively translates
  npm/pnpm/yarn flags and hard-errors on unknown ones. Exception: shorthand
  flags and verbs with semantic drift (`npm init` ≠ `bun init`) →
  `no-equivalent` or explicit notice.
- **pip → `uv pip`:** uniform prefix map; flags pass; table carries the
  documented divergences as notices (pip.conf/`PIP_INDEX_URL` ignored,
  multi-index strategy, name normalization in `pip list` output).
- **virtualenv → `uv venv`:** *expand shorthands, never pass blindly* —
  `-c` means `--copies` in virtualenv but `--clear` in uv venv (verified).
  `--copies`, `--symlink-app-data`, `--no-download`, `--activators`,
  seed-package pins → `no-equivalent`.

## 5. WSL shims

`scan` enumerates a default distro's `/usr/bin` for tools in the WSL domain
list (or a user list) and writes `<tool>.exe` shims of kind `wsl`.

Invocation strategy (all points empirically verified on WSL 3.0.5.0):

- **Always `wsl.exe --exec <bin> <args>`** — default `wsl <cmd>` mode
  re-quotes argv and eats backslashes; `--exec` preserves argv exactly.
- **CWD:** pass `--cd <current-dir>` (Windows paths map to `/mnt/<drive>`
  automatically). If current dir is a **UNC path**, WSL falls back to `$HOME`
  with a stderr warning — the stub prints its own louder warning ("running
  with cwd $HOME; UNC cwd is not supported by WSL").
- **Path args:** translate Windows absolute paths in arguments to
  `/mnt/<drive>/...` (never hardcode `/mnt/c` — mount root is configurable;
  stub reads the automount root once via `wsl --exec sh -c 'grep root
  /etc/wsl.conf 2>/dev/null'` and caches it in the shim config; standard
  `/mnt/<drive>` fallback). Relative paths pass through unchanged (cwd is
  already right). UNC args → fail loudly ("cannot translate \\server\share
  for WSL").
- **Exit codes** pass through (verified).
- **Signals are broken upstream:** with piped stdin, Ctrl+C never reaches
  the Linux process (WSL#42362, verified). The stub cannot fix this; it
  documents it in `status` output for wsl shims ("interactive Ctrl+C works
  at the console; piped automation can't interrupt").
- **Encoding:** stub treats `--exec` output as raw bytes (correct default);
  only management commands output UTF-16LE, which we don't use at shim
  runtime.
- **Performance:** ~390 ms warm / ~4.6 s cold per call (measured). `status`
  reports this cost per wsl shim so users aren't surprised.

## 6. Detection, collisions, failure UX

**`altshim scan`** (locked: install-time hooks deferred; scan is v1's
mechanism):

1. Detect: which alternatives are installed (bun? pnpm? yarn? uv?; WSL
   default distro + requested tools)?
2. **Route choice:** for each missing tool with ≥1 installed alternative:
   exactly one candidate → route there (printed, not silent: "npm → bun
   (only JS alternative installed)"); multiple candidates → interactive
   pick, or non-interactive via `--to <tool>` (error listing the choices
   if omitted); user pin wins: `route = { npm = "bun" }` in
   `~/.altshim/config.toml`. Missing pair table → loud skip with hint.
3. Compute shim plan: names to create, target, kind.
4. **Collision rule (locked-by-research):** never create a shim for a name
   that already resolves elsewhere on PATH. Report as "conflict — npm is
   installed at C:\...\npm.exe; not shimming (use `altshim scan --force`)"
5. Dry-run by default; `--apply` writes shim copies + `shims.toml`.
6. PATH: check shim dir is on PATH; if not, print the exact PowerShell/cmd
   snippet to add it (never edit PATH silently).

**Resolution/fallback policy:** an unresolved mapping falls through to the
next PATH entry with the same name (mise pattern), never a hard dead end;
`altshim config strict = true` disables fallthrough (opt-in loudness, per
user preference). Known trap surfaced in `status`: silent fallthrough can
run an unrelated system binary.

**Fail-loud message shape** (every unmapped verb/flag, all domains):

```
altshim: npm shim → bun 1.4.4
  no mapping for: npm config
  npm config has no bun equivalent.
  run natively instead:  (none — edit bunfig.toml / .npmrc directly)
  override this mapping: ~/.altshim/overrides/npm.toml
  docs: https://... (table source)
```

One-time divergence notices (e.g. bun lifecycle-script behavior) print on
first use per tool version, suppressed by `ALTSHIM_QUIET=1`. The shim never
mutates any config silently (anti-pattern taken from corepack's
`packageManager` auto-set).

## 7. Testing strategy

- **Stub integration tests on Windows** (the load-bearing layer):
  - CreateProcess matrix from IDEA.md as regression tests (bare name
    resolution, `.cmd` refusal, PATHEXT paths via cmd/PowerShell).
  - argv fidelity: args with spaces/backslashes/quotes survive to the
    target (canary: `echo`-style target printing argv).
  - exit-code passthrough; child-PATH cleanup; `--verbose` output.
- **Mapping-table unit tests:** every verb/flag in a table resolves against
  a fixture of real CLI `--help` output snapshots (bun/uv versions pinned
  in CI); unknown-flag cases assert the loud failure.
- **WSL tests (skipped when WSL absent):** `--exec` argv preservation,
  path translation incl. automount-root override, UNC cwd warning, exit
  codes.
- **CLI tests:** scan plan correctness (incl. collision cases), overrides
  merge order, status output.

## 8. Platform note (v1 Windows, design keeps doors open)

v1 targets Windows (both itches live there). The stub/config design is
portable: on Unix the same tables generate symlink shims (the trivially
easy case), and `wsl` shims become a generic "remote exec" kind. Nothing in
the table format is Windows-specific.

## 9. Decisions (resolved 2026-12-27 — doc APPROVED)

1. **Language: Rust** (user approved).
2. **Shim dir + config: `%LOCALAPPDATA%\altshim\`** (user approved);
   overrides stay at `~/.altshim/overrides/` (locked earlier).
3. **`scan` defaults: js + python enabled, wsl opt-in** (user approved) —
   scan still reports WSL findings when a distro is present.
4. **Divergence notices: print once per tool version** (user approved),
   `ALTSHIM_QUIET=1` suppresses.
