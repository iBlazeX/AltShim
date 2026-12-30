use altshim_common::{Kind, Mapping, ShimConfig, ShimEntry};
use std::path::{Path, PathBuf};

// Shim name from a filename: lowercase FIRST, then strip .exe (mirrors
// role()) so a copy named NPM.EXE maps to the "npm" config entry.
fn shim_name_from(filename: &str) -> Option<String> {
    let base = filename.to_lowercase();
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    (!base.is_empty()).then(|| base.to_string())
}

fn shim_name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let fname = exe.file_name()?.to_str()?;
    shim_name_from(fname)
}

fn config_path() -> PathBuf {
    // Overridable for tests (spec §3 step 2).
    if let Some(p) = std::env::var_os("ALTSHIM_CONFIG") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("altshim").join("shims.toml")
}

// Spec §6 six-line fail-loud shape; exit code 2.
#[derive(Debug)]
struct FailLoud {
    shim: String,
    target: String,
    asked: String,
    why: String,
    suggestion: Option<String>,
}

impl FailLoud {
    fn emit(self) -> ! {
        eprintln!("altshim: {} shim → {}", self.shim, self.target);
        eprintln!("  no mapping for: {}", self.asked);
        eprintln!("  {}", self.why);
        match self.suggestion {
            Some(s) => eprintln!("  run natively instead:  {s}"),
            None => eprintln!("  run natively instead:  (none)"),
        }
        let hint = if self.target == "?" || self.target.is_empty() {
            format!("~/.altshim/overrides/{}.toml", self.shim)
        } else {
            format!(
                "~/.altshim/overrides/{}/{}.toml",
                self.shim, self.target
            )
        };
        eprintln!("  override this mapping: {hint}");
        eprintln!("  docs: see mappings/ tables shipped with altshim");
        std::process::exit(2);
    }
}

fn entry_kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Forward => "forward",
        Kind::Mapped => "mapped",
        Kind::Wsl => "wsl",
    }
}

enum CommandSpec {
    Windows {
        program: String,
        args: Vec<String>,
    },
    Wsl {
        cd: PathBuf,
        bin: String,
        args: Vec<String>,
    },
}

fn build_spec(entry: &ShimEntry, shim: &str, args: Vec<String>) -> Result<CommandSpec, FailLoud> {
    match entry.kind {
        Kind::Forward => Ok(CommandSpec::Windows {
            program: entry.target.clone(),
            args,
        }),
        Kind::Wsl => Ok(CommandSpec::Wsl {
            cd: std::env::current_dir().unwrap_or_default(),
            bin: entry.target.clone(),
            args,
        }),
        Kind::Mapped => {
            // The mapping table travels inline in the config entry (design §2:
            // the stub reads exactly one config file). Missing/garbled table
            // = stale shim (Review Focus 5).
            let table_text = match entry.table.as_deref() {
                Some(t) if !t.trim().is_empty() => t,
                _ => FailLoud {
                    shim: shim.to_string(),
                    target: entry.target.clone(),
                    asked: args.join(" "),
                    why: "stale shim — run `altshim scan`".into(),
                    suggestion: Some("altshim scan".to_string()),
                }
                .emit(),
            };
            let m = match Mapping::parse(table_text) {
                Ok(m) => m,
                Err(e) => FailLoud {
                    shim: shim.to_string(),
                    target: entry.target.clone(),
                    asked: args.join(" "),
                    why: format!("stale shim (garbled mapping table: {e}) — run `altshim scan`"),
                    suggestion: Some("altshim scan".to_string()),
                }
                .emit(),
            };
            if args.is_empty() {
                FailLoud {
                    shim: m.from.clone(),
                    target: m.to_command.clone(),
                    asked: format!("{} <no arguments>", m.from),
                    why: format!("{} requires a verb", m.from),
                    suggestion: None,
                }
                .emit()
            }
            // Two-word verbs first (`yarn global add`), then one-word.
            let two = if args.len() >= 2 {
                Some(format!("{} {}", args[0], args[1]))
            } else {
                None
            };
            let strict = entry.strict.unwrap_or(false);
            let (mapped_to, rest): (String, &[String]) = if let Some(to) =
                two.as_deref().and_then(|k| m.verbs.get(k))
            {
                (to.clone(), &args[2..])
            } else if let Some(to) = m.verbs.get(&args[0]) {
                (to.clone(), &args[1..])
            } else if m.no_equivalent.contains(&args[0]) {
                // Unmapped verb: spec §6 — fall through to the next PATH
                // entry with the same name unless strict is set.
                return fallthrough_or_fail(entry, shim, &m, &args, strict);
            } else if args[0].starts_with('-') {
                // Unmapped leading flag: pass through verbatim — the target
                // CLI hard-errors on truly unknown ones (bun's own model).
                let mut final_args: Vec<String> = Vec::new();
                if let Some(p) = &m.to_prefix {
                    final_args.push(p.clone());
                }
                final_args.extend(args.iter().cloned());
                emit_notices(&m);
                return Ok(CommandSpec::Windows {
                    program: entry.target.clone(),
                    args: final_args,
                });
            } else if m.to_prefix.is_some() {
                // Positional-first CLI (virtualenv/venv): pass argv through
                // with the prefix inserted — but never blindly carry a
                // no-equivalent flag (the -c/--copies collision).
                for a in args.iter() {
                    // C4 ruling: in a positional run only explicitly mapped
                    // flags may pass through — no-equivalent flags (-c) and
                    // unknown flags would silently change meaning.
                    if a.starts_with('-') && !m.verbs.contains_key(a) {
                        unmapped_fail(&m, a);
                    }
                }
                let mut final_args: Vec<String> = Vec::new();
                if let Some(p) = &m.to_prefix {
                    final_args.push(p.clone());
                }
                final_args.extend(args.iter().cloned());
                emit_notices(&m);
                return Ok(CommandSpec::Windows {
                    program: entry.target.clone(),
                    args: final_args,
                });
            } else {
                return fallthrough_or_fail(entry, shim, &m, &args, strict);
            };
            let mut final_args: Vec<String> = Vec::new();
            if let Some(p) = &m.to_prefix {
                final_args.push(p.clone());
            }
            final_args.extend(mapped_to.split(' ').map(str::to_string));
            final_args.extend(rest.iter().cloned());
            emit_notices(&m);
            Ok(CommandSpec::Windows {
                program: entry.target.clone(),
                args: final_args,
            })
        }
    }
}

// Unmapped verb handling (spec §6): fall through to the next PATH entry with
// the same name — the original argv goes to that binary verbatim — unless the
// entry is strict; a dead end (no same-named binary) stays loud.
fn fallthrough_or_fail(
    _entry: &ShimEntry,
    shim: &str,
    m: &Mapping,
    args: &[String],
    strict: bool,
) -> Result<CommandSpec, FailLoud> {
    if strict {
        return Err(FailLoud {
            shim: m.from.clone(),
            target: m.to_command.clone(),
            asked: format!("{} {}", m.from, args[0]),
            why: format!(
                "{} {} has no {} equivalent{}",
                m.from,
                args[0],
                m.to_command,
                if m.no_equivalent.iter().any(|v| v == &args[0]) { "." } else { " (unmapped)" }
            ),
            suggestion: None,
        });
    }
    let next = resolve_program(&format!("{shim}.exe"), &cleaned_path_dirs());
    if next.is_some() {
        emit_notices(m);
        Ok(CommandSpec::Windows {
            program: shim.to_string(),
            args: args.to_vec(),
        })
    } else {
        Err(FailLoud {
            shim: m.from.clone(),
            target: m.to_command.clone(),
            asked: format!("{} {}", m.from, args[0]),
            why: format!(
                "{} {} has no {} equivalent{}",
                m.from,
                args[0],
                m.to_command,
                if m.no_equivalent.iter().any(|v| v == &args[0]) { "." } else { " (unmapped)" }
            ),
            suggestion: None,
        })
    }
}

fn unmapped_fail(m: &Mapping, verb: &str) -> ! {
    let listed = m.no_equivalent.iter().any(|v| v == verb);
    FailLoud {
        shim: m.from.clone(),
        target: m.to_command.clone(),
        asked: format!("{} {}", m.from, verb),
        why: format!(
            "{} {} has no {} equivalent{}",
            m.from,
            verb,
            m.to_command,
            if listed { "." } else { " (unmapped)" }
        ),
        suggestion: None,
    }
    .emit()
}

fn notices_path() -> PathBuf {
    if let Some(p) = std::env::var_os("ALTSHIM_NOTICES") {
        return PathBuf::from(p);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("altshim").join("notices.json")
}

// Divergence notices print once per (from, target) — v1 keys on the tool pair
// only; the stub never spawns the target just to learn its version.
fn emit_notices(m: &Mapping) {
    if m.divergence_notices.is_empty() {
        return;
    }
    if std::env::var("ALTSHIM_QUIET").as_deref() == Ok("1") {
        return;
    }
    let key = format!("{}→{}", m.from, m.to_command);
    let path = notices_path();
    let seen = std::fs::read_to_string(&path).unwrap_or_default();
    if seen.split('"').any(|s| s == key) {
        return;
    }
    eprintln!("[divergence-notices] {} → {}:", m.from, m.to_command);
    for n in &m.divergence_notices {
        eprintln!("[divergence-notices]   {n}");
    }
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut entries = seen.split('"').skip(1).step_by(2).map(str::to_string).collect::<Vec<_>>();
    entries.push(key);
    let body = entries
        .iter()
        .map(|e| format!("\"{e}\""))
        .collect::<Vec<_>>()
        .join(",");
    let _ = std::fs::write(&path, format!("[{body}]"));
}

// Parent PATH minus our own shim dir (Volta#492 pattern).
fn cleaned_path_dirs() -> Vec<PathBuf> {
    let own_dir = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf));
    let raw = std::env::var("PATH").unwrap_or_default();
    raw.split(';')
        .filter(|s| !s.is_empty())
        .filter(|s| {
            let p = PathBuf::from(s);
            match &own_dir {
                Some(o) => {
                    let a = p.canonicalize().ok();
                    let b = o.canonicalize().ok();
                    a != b
                }
                None => true,
            }
        })
        .map(PathBuf::from)
        .collect()
}

// Resolve a bare program name against the CLEANED PATH ourselves:
// CreateProcess would use the parent's PATH (which still contains the shim
// dir) and recurse into our own stub copies.
fn resolve_program(program: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    if program.contains('\\') || program.contains('/') {
        let p = PathBuf::from(program);
        return if p.exists() { Some(p) } else { None };
    }
    for d in dirs {
        for cand in [program, &format!("{program}.exe")] {
            let p = d.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

// Windows absolute path → WSL path via the automount root. None = not a
// Windows absolute path (leave unchanged) or UNC (caller fails loud).
fn translate_path(p: &str, root: &str) -> Option<String> {
    if p.starts_with(r"\\") || p.starts_with("//") {
        return None; // UNC
    }
    let bytes = p.as_bytes();
    if bytes.len() < 2 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return None; // relative or already-POSIX
    }
    let drive = bytes[0].to_ascii_lowercase() as char;
    let rest = p[2..].trim_start_matches(['\\', '/']).replace('\\', "/");
    Some(format!("{root}/{drive}/{rest}"))
}

fn locate_wsl() -> PathBuf {
    let system = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
    let sys32 = system.join("System32").join("wsl.exe");
    if sys32.exists() {
        return sys32;
    }
    // 32-bit parent process → real System32 is masked as Sysnative.
    let sysnative = system.join("Sysnative").join("wsl.exe");
    if sysnative.exists() {
        return sysnative;
    }
    sys32
}

fn run_wsl(spec: CommandSpec, shim: &str, root: &str) -> i32 {
    let CommandSpec::Wsl { cd, bin, args } = spec else {
        unreachable!("run_wsl called with non-wsl spec");
    };
    let wsl = locate_wsl();
    let mut cmd_args: Vec<String> = Vec::new();
    let cwd_str = cd.to_string_lossy().into_owned();
    if cwd_str.starts_with(r"\\") || cwd_str.starts_with("//") {
        eprintln!("altshim[{shim}]: UNC cwd not supported by WSL — running with $HOME");
    } else {
        cmd_args.push("--cd".into());
        cmd_args.push(cwd_str);
    }
    cmd_args.push("--exec".into());
    cmd_args.push(bin.clone());
    for a in &args {
        if a.starts_with(r"\\") || a.starts_with("//") {
            FailLoud {
                shim: shim.to_string(),
                target: format!("wsl:{bin}"),
                asked: a.clone(),
                why: format!("cannot translate {a} for WSL (UNC paths have no WSL form)"),
                suggestion: None,
            }
            .emit();
        }
        match translate_path(a, root) {
            Some(t) => cmd_args.push(t),
            None => cmd_args.push(a.clone()),
        }
    }
    match std::process::Command::new(&wsl).args(&cmd_args).status() {
        Ok(status) => status.code().unwrap_or(1),
        Err(e) => FailLoud {
            shim: shim.to_string(),
            target: wsl.to_string_lossy().into_owned(),
            asked: cmd_args.join(" "),
            why: format!("failed to launch wsl.exe: {e}"),
            suggestion: None,
        }
        .emit(),
    }
}

fn run(spec: CommandSpec, shim: &str, root: &str) -> i32 {
    match spec {
        CommandSpec::Windows { program, args } => {
            let dirs = cleaned_path_dirs();
            let resolved = match resolve_program(&program, &dirs) {
                Some(p) => p,
                None => FailLoud {
                    shim: shim.to_string(),
                    target: program.clone(),
                    asked: args.join(" "),
                    why: format!("target `{program}` not found on PATH (shim dir excluded)"),
                    suggestion: Some("altshim scan".to_string()),
                }
                .emit(),
            };
            let mut cmd = std::process::Command::new(&resolved);
            cmd.args(&args);
            cmd.env(
                "PATH",
                dirs.iter()
                    .map(|d| d.to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join(";"),
            );
            match cmd.status() {
                Ok(status) => status.code().unwrap_or(1),
                Err(e) => FailLoud {
                    shim: shim.to_string(),
                    target: resolved.to_string_lossy().into_owned(),
                    asked: args.join(" "),
                    why: format!("failed to launch target: {e}"),
                    suggestion: None,
                }
                .emit(),
            }
        }
        CommandSpec::Wsl { .. } => run_wsl(spec, shim, root),
    }
}

// Shim-mode entry (single binary: any filename other than altshim[.exe]).
pub fn main_flow() {
    let name = shim_name().unwrap_or_else(|| {
        FailLoud {
            shim: "unknown".into(),
            target: "?".into(),
            asked: "<unresolved shim name>".into(),
            why: "the stub could not resolve its own shim name from the executable filename".into(),
            suggestion: None,
        }
        .emit()
    });
    let cfg = match ShimConfig::load(&config_path()) {
        Ok(c) => c,
        Err(_) => FailLoud {
            shim: name.clone(),
            target: "?".into(),
            asked: "<config lookup>".into(),
            why: "stale shim — run `altshim scan`".into(),
            suggestion: Some("altshim scan".into()),
        }
        .emit(),
    };
    let entry = match cfg.shims.get(&name) {
        Some(e) => e,
        None => FailLoud {
            shim: name.clone(),
            target: "?".into(),
            asked: "<any invocation>".into(),
            why: "stale shim — run `altshim scan`".into(),
            suggestion: Some("altshim scan".into()),
        }
        .emit(),
    };
    if let Some(domain) = entry.domain.strip_prefix("disabled:") {
        FailLoud {
            shim: name.clone(),
            target: entry.target.clone(),
            asked: "<any invocation>".into(),
            why: format!("domain disabled — altshim enable {domain}"),
            suggestion: Some(format!("altshim enable {domain}")),
        }
        .emit();
    }

    // `--verbose` (first arg): print the exact final command line, still run.
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let verbose = args.first().map(|a| a == "--verbose").unwrap_or(false);
    if verbose {
        args.remove(0);
    }

    let spec = match build_spec(entry, &name, args) {
        Ok(s) => s,
        Err(f) => f.emit(),
    };
    if verbose {
        match &spec {
            CommandSpec::Windows { program, args } => {
                eprintln!("altshim[{name}] → {program} {}", args.join(" "));
            }
            CommandSpec::Wsl { cd, bin, args } => {
                eprintln!(
                    "altshim[{name}] → wsl.exe --cd {} --exec {bin} {}",
                    cd.display(),
                    args.join(" ")
                );
            }
        }
    }

    let root = entry
        .extra
        .clone()
        .unwrap_or_else(|| "/mnt".to_string());
    let code = run(spec, &name, &root);
    std::process::exit(code);
}

#[cfg(test)]
mod translate_path_tests {
    use super::translate_path;

    #[test]
    fn drive_letter_absolute_translates_with_default_root() {
        assert_eq!(translate_path(r"C:\a b\c", "/mnt").as_deref(), Some("/mnt/c/a b/c"));
    }

    #[test]
    fn drive_letter_absolute_translates_with_custom_root() {
        assert_eq!(translate_path(r"C:\a\c", "/data").as_deref(), Some("/data/c/a/c"));
    }

    #[test]
    fn forward_slash_drive_paths_translate() {
        assert_eq!(translate_path("C:/x/y", "/mnt").as_deref(), Some("/mnt/c/x/y"));
    }

    #[test]
    fn relative_paths_pass_through_untranslated() {
        assert_eq!(translate_path("relative/path", "/mnt"), None);
        assert_eq!(translate_path("a b", "/mnt"), None);
    }

    #[test]
    fn unc_paths_are_not_translatable() {
        assert_eq!(translate_path(r"\\server\share\x", "/mnt"), None);
    }

    #[test]
    fn plain_args_are_not_translatable() {
        assert_eq!(translate_path("--flag", "/mnt"), None);
        assert_eq!(translate_path("/mnt/already/linux", "/mnt"), None);
    }
}

#[cfg(test)]
mod name_tests {
    use super::*;

    // Final-review I2: shim_name must mirror role()'s case handling —
    // lowercase FIRST, then strip .exe — so a copy named NPM.EXE maps to the
    // "npm" config entry, not "npm.exe".
    #[test]
    fn shim_name_lowercases_before_stripping() {
        assert_eq!(shim_name_from("npm.exe").as_deref(), Some("npm"));
        assert_eq!(shim_name_from("NPM.EXE").as_deref(), Some("npm"));
        assert_eq!(shim_name_from("AltShim.EXE").as_deref(), Some("altshim"));
        assert_eq!(shim_name_from("gcc").as_deref(), Some("gcc"));
    }
}
