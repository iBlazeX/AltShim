use crate::config::read_pins;
use altshim_common::{Kind, ShimConfig};
use std::path::PathBuf;

fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("ALTSHIM_HOME") {
        return PathBuf::from(h);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("altshim")
}

fn config_toml() -> String {
    std::fs::read_to_string(home_dir().join("config.toml")).unwrap_or_default()
}

fn strict_enabled() -> bool {
    read_pins().strict
}

// First PATH hit for `name` outside the shim dir, or None.
fn shadow_of(name: &str) -> Option<PathBuf> {
    let shim_dir = home_dir().join("shims");
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| !crate::detect::same_dir(d, &shim_dir))
        .find_map(|d| {
            for cand in [format!("{name}.exe"), name.to_string()] {
                let p = d.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
            None
        })
}

fn live_version(target: &str) -> Option<String> {
    let dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let path = dirs
        .iter()
        .find_map(|d| {
            for cand in [format!("{target}.exe"), target.to_string()] {
                let p = d.join(cand);
                if p.is_file() {
                    return Some(p);
                }
            }
            None
        })
        .unwrap_or_else(|| PathBuf::from(target));
    let out = std::process::Command::new(path).arg("--version").output().ok()?;
    if !out.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .to_string();
    (!line.is_empty()).then_some(line)
}

// `altshim status`: shim → target (+version, resolved live) → shadows.
pub fn status() -> String {
    let cfg = ShimConfig::load(&home_dir().join("shims.toml")).unwrap_or_default();
    let mut out = String::new();
    out.push_str(&format!(
        "altshim status (strict: {})\n",
        if strict_enabled() { "on" } else { "off" }
    ));
    out.push_str("shim      target (+version)              shadows\n");
    let crate_version = env!("CARGO_PKG_VERSION");
    let mut stale = 0usize;
    let total = cfg.shims.len();
    if cfg.shims.is_empty() {
        out.push_str("  (no shims — run `altshim scan`)\n");
    }
    for (name, e) in &cfg.shims {
        let version = live_version(&e.target)
            .map(|v| format!(" ({v})"))
            .unwrap_or_default();
        let shadow = shadow_of(name)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "—".into());
        out.push_str(&format!(
            "{name:<9} {}{version:<22} {shadow}\n",
            e.target
        ));
        if e.version != crate_version {
            stale += 1;
            out.push_str("          STALE — run: altshim scan --apply\n");
        }
        if e.kind == Kind::Wsl {
            out.push_str(
                "          wsl shim: ~390 ms/call warm (~4.6 s cold); interactive Ctrl+C works at the console, piped automation can't interrupt (WSL#42362)\n",
            );
        }
        if e.domain.starts_with("disabled:") {
            out.push_str(&format!(
                "          disabled — `altshim enable {}` restores it\n",
                e.domain.trim_start_matches("disabled:")
            ));
        }
    }
    if total > 0 {
        out.push_str(&format!("\n{stale} of {total} shims stale\n"));
    }
    out
}

pub fn remove(name: &str) -> std::io::Result<()> {
    let home = home_dir();
    let shim = home.join("shims").join(format!("{name}.exe"));
    if shim.exists() {
        std::fs::remove_file(shim)?;
    }
    let mut cfg = ShimConfig::load(&home.join("shims.toml")).unwrap_or_default();
    cfg.shims.remove(name);
    write_config(&cfg, &home.join("shims.toml"))
}

// Rewrite the config's domain fields; a disabled entry keeps its file and
// data but the stub refuses it until `enable` restores the domain.
pub fn set_domain_enabled(domain: &str, enabled: bool) -> std::io::Result<usize> {
    let home = home_dir();
    let path = home.join("shims.toml");
    let mut cfg = ShimConfig::load(&path).unwrap_or_default();
    let mut n = 0;
    for e in cfg.shims.values_mut() {
        if enabled && e.domain == format!("disabled:{domain}") {
            e.domain = domain.to_string();
            n += 1;
        } else if !enabled && e.domain == domain {
            e.domain = format!("disabled:{domain}");
            n += 1;
        }
    }
    write_config(&cfg, &path)?;
    Ok(n)
}

fn write_config(cfg: &ShimConfig, path: &PathBuf) -> std::io::Result<()> {
    match cfg.write(path) {
        Ok(()) => Ok(()),
        Err(altshim_common::CommonError::Io(io)) => Err(io),
        Err(other) => Err(std::io::Error::new(std::io::ErrorKind::InvalidData, other.to_string())),
    }
}
