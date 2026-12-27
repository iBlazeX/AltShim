use altshim_common::ShimConfig;
use std::path::PathBuf;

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
fn fail_loud(shim: &str, target: &str, asked: &str, why: &str, suggestion: Option<&str>) -> ! {
    eprintln!("altshim: {shim} shim → {target}");
    eprintln!("  no mapping for: {asked}");
    eprintln!("  {why}");
    match suggestion {
        Some(s) => eprintln!("  run natively instead:  {s}"),
        None => eprintln!("  run natively instead:  (none)"),
    }
    eprintln!("  override this mapping: ~/.altshim/overrides/{shim}.toml");
    eprintln!("  docs: see mappings/{shim}/ tables shipped with altshim");
    std::process::exit(2);
}

fn main() {
    let name = shim_name().unwrap_or_else(|| fail_loud("unknown", "?", "<unresolved shim name>", "the stub could not resolve its own shim name from the executable filename", None));
    let cfg = match ShimConfig::load(&config_path()) {
        Ok(c) => c,
        Err(_) => fail_loud(&name, "?", "<config lookup>", "stale shim — run `altshim scan`", Some("altshim scan")),
    };
    match cfg.shims.get(&name) {
        Some(entry) => {
            // Kinds forward/mapped/wsl are implemented in later tasks.
            fail_loud(&name, &entry.target, "<execution>", format!("kind `{}` is not implemented in this stub build", entry_kind_name(entry.kind)).as_str(), Some("update altshim"));
        }
        None => fail_loud(&name, "?", "<any invocation>", "stale shim — run `altshim scan`", Some("altshim scan")),
    }
}

fn entry_kind_name(kind: altshim_common::Kind) -> &'static str {
    match kind {
        altshim_common::Kind::Forward => "forward",
        altshim_common::Kind::Mapped => "mapped",
        altshim_common::Kind::Wsl => "wsl",
    }
}
