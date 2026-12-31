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

// `altshim status`: a human report — where shims live, what each routes to,
// live versions, and anything that needs attention.
pub fn status() -> String {
    use colored::Colorize;
    let cfg = ShimConfig::load(&home_dir().join("shims.toml")).unwrap_or_default();
    let crate_version = env!("CARGO_PKG_VERSION");
    let shims_dir = home_dir().join("shims");
    let on_path = crate::detect::shim_dir_on_path();

    let mut out = String::new();
    out.push_str(&format!(
        "  {}\n",
        format!("AltShim v{crate_version}").cyan()
    ));
    out.push_str(&format!(
        "  shims dir : {} ({})\n",
        shims_dir.display(),
        if on_path {
            "on PATH".green().to_string()
        } else {
            "NOT on PATH".red().to_string()
        }
    ));
    out.push_str(&format!(
        "  strict    : {}\n",
        if strict_enabled() { "on" } else { "off" }
    ));

    if cfg.shims.is_empty() {
        out.push_str(&format!(
            "\n  {}\n",
            "no shims yet -- run `altshim` and choose Map".yellow()
        ));
        return out;
    }

    out.push_str("\n  shims:\n");
    let mut stale = 0usize;
    for (name, e) in &cfg.shims {
        if e.domain.starts_with("disabled:") {
            let d = e.domain.trim_start_matches("disabled:");
            out.push_str(&format!(
                "    {:<10} {} {}\n",
                name,
                "->".dimmed(),
                format!("disabled ({d}) -- `altshim enable {d}` restores it",).yellow()
            ));
            continue;
        }
        let version = live_version(&e.target);
        let stale_here = e.version != crate_version;
        let target_col = match (&version, stale_here) {
            (_, true) => format!("{}", e.target.red()),
            (Some(v), false) => format!("{} {}", e.target, v.dimmed()),
            (None, false) => format!("{} {}", e.target, "(target not found)".red()),
        };
        let mut state = if stale_here {
            stale += 1;
            format!("{}", "STALE -- re-map to refresh".yellow())
        } else {
            format!("{}", "active".green())
        };
        if e.kind == Kind::Wsl {
            state.push_str(&format!(
                "  {}",
                "wsl: ~390 ms/call; Ctrl+C only at the console".dimmed()
            ));
        }
        out.push_str(&format!(
            "    {:<10} {} {}\n",
            name,
            "->".dimmed(),
            target_col
        ));
        out.push_str(&format!("    {:<10} {}\n", "", state));
    }
    if stale > 0 {
        out.push_str(&format!(
            "\n  {}\n",
            format!("{stale} of {} shims stale -- run `altshim scan --apply` to refresh", cfg.shims.len()).yellow()
        ));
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
