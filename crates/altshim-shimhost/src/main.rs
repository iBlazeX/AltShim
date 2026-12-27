use altshim_common::{Kind, ShimConfig, ShimEntry};
use std::path::{Path, PathBuf};

// Shim name from our own executable filename (strip .exe, case-insensitive).
fn shim_name() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let fname = exe.file_name()?.to_str()?;
    let base = fname.strip_suffix(".exe").unwrap_or(fname);
    (!base.is_empty()).then(|| base.to_lowercase())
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
        eprintln!(
            "  override this mapping: ~/.altshim/overrides/{}.toml",
            self.shim
        );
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
        Kind::Mapped => Err(FailLoud {
            shim: shim.to_string(),
            target: entry.target.clone(),
            asked: args.join(" "),
            why: "mapped kind is not implemented in this stub build".into(),
            suggestion: Some("update altshim".into()),
        }),
    }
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

fn run(spec: CommandSpec, shim: &str) -> i32 {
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
        CommandSpec::Wsl { .. } => FailLoud {
            shim: shim.to_string(),
            target: "wsl".into(),
            asked: String::new(),
            why: "wsl kind is not implemented in this stub build".into(),
            suggestion: Some("update altshim".into()),
        }
        .emit(),
    }
}

fn main() {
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

    let code = run(spec, &name);
    std::process::exit(code);
}
