# altshim

PATH shims for Windows that route **missing** tool names to **installed
alternatives** — with loud failure where the CLIs differ.

`npm` missing but bun installed? `altshim scan` detects it and (with
`--apply`) drops `npm.exe`, `pnpm.exe`, `yarn.exe`, `npx.exe` shims into
`%LOCALAPPDATA%\altshim\shims` that translate to bun — mapping verbs
(`npm uninstall x` → `bun remove x`), passing flags through verbatim, and
**failing loudly with the six-line message** on anything bun has no
equivalent for. Same for `pip`/`virtualenv`/`venv` → uv, and (opt-in) WSL
toolchains like `gcc`/`make`.

Targets are your choice: any (from → target) pair with a shipped or
user-supplied mapping table. bun/uv pairs ship first.

## Install

One line (PowerShell):

```
irm https://raw.githubusercontent.com/iBlazeX/AltShim/master/scripts/install.ps1 | iex
```

This downloads the right-arch `altshim.exe` from the latest release into
`%LOCALAPPDATA%\Programs\AltShim`, runs `altshim scan --apply`, and prints
the PATH snippet. It is **guided**: it asks for the install location and
whether to add the shim dir to your User PATH (answer `y` — that is the one
documented, user-initiated exception to "never edit PATH itself"; `-AddToPath`
pre-answers it). If nothing can be shimmed yet it says exactly what to
install (e.g. bun) instead of dumping skip lines. Non-interactive
automation: pass `-NonInteractive`.

Manual install (single binary — one exe is both CLI and shim):

1. Copy `altshim.exe` anywhere (e.g. `%LOCALAPPDATA%\Programs\AltShim`).
2. Run:

```
altshim scan            # dry run: shows what would be created
altshim scan --apply    # writes shim copies + %LOCALAPPDATA%\altshim\shims.toml
```

3. If the shim dir is not on PATH, altshim prints the exact PowerShell and
   cmd snippets to add it. **altshim never edits PATH itself.**

Upgrading: repeat the install one-liner (or run `altshim scan --apply`
after replacing `altshim.exe`) — every shim copy is refreshed and
re-stamped; `altshim status` reports `N of M shims stale` until then.

## Commands

| command | what it does |
| --- | --- |
| `altshim scan [--apply] [--force] [--to <tool>] [--domain wsl]` | detect + plan (+ write). `--force` shims names that already resolve elsewhere on PATH. `--to` picks the target when several are installed. |
| `altshim status` | shim → target (+live version) → what it shadows; wsl rows carry the ~390 ms/call note. |
| `altshim remove <name>` | delete that shim copy + its config entry. |
| `altshim enable\|disable <domain>` | disable keeps the shim file but the stub refuses with `domain disabled — altshim enable <domain>`. |

## Routing

pin (`route = { npm = "bun" }` in `~/.altshim/config.toml`, `strict = true`
disables fallthrough) → `--to` → single candidate auto-routes (printed) →
several candidates → error listing the choices → no mapping → loud skip
with an override hint.

## Overrides

Shipped tables live in `mappings/<from>/<target>.toml` and are embedded at
build time. A user file with the same pair name fully replaces the shipped
one:

```
~/.altshim/overrides/npm/bun.toml
```

Verb tables are single- or two-word keys mapping to target command
fragments (`"global add" = "add -g"`); flags pass through verbatim for the
JS domain; `to_prefix` inserts a fixed fragment (`pip` → `uv pip …`).

## Known limits

- **WSL signals are broken upstream**: with piped stdin, Ctrl+C never
  reaches the Linux process (microsoft/WSL#42362, open in 3.0.5.0).
  Interactive Ctrl+C at the console works. `status` says so per wsl shim.
- **SmartScreen**: the stub is unsigned; first run may prompt.
- **Divergence notices** (e.g. bun skipping lifecycle scripts) print once
  per tool pair; `ALTSHIM_QUIET=1` silences them.
- CreateProcess on current Windows builds still will not resolve a bare
  `.cmd` name — which is exactly why shims are `.exe` copies.
- Unresolved mapped verbs fall through to the next PATH entry with the
  same name unless `strict = true` (scan-time decision recorded in the
  config; the stub itself fails loud).
