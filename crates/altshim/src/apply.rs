use crate::plan::ScanPlan;
use altshim_common::{Kind, ShimConfig};
use std::path::PathBuf;

#[derive(Debug, Default)]
pub struct ApplyReport {
    pub created: Vec<String>,
    pub conflicts_reported: Vec<String>,
    pub path_message: Option<String>,
    // minor #1: shims whose target tool no longer probes as installed.
    pub removed: Vec<String>,
    // final review I3: create requests that hit a disabled domain.
    pub left_disabled: Vec<String>,
}

fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("ALTSHIM_HOME") {
        return PathBuf::from(h);
    }
    // v0.4 single-folder layout: shims live next to the running exe.
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn stub_source() -> PathBuf {
    if let Some(s) = std::env::var_os("ALTSHIM_STUB_EXE") {
        return PathBuf::from(s);
    }
    // Single binary: shim copies are full copies of ourselves.
    std::env::current_exe().unwrap_or_else(|_| PathBuf::from("altshim.exe"))
}

// Copies the stub per create entry, merges entries into shims.toml, and
// reports PATH guidance. Never edits PATH itself (spec §6).
pub fn apply(plan: &ScanPlan, force: bool) -> std::io::Result<ApplyReport> {
    let home = home_dir();
    let shims = &home;
    std::fs::create_dir_all(&shims)?;
    let stub = stub_source();
    let mut cfg = match ShimConfig::load(&home.join("shims.toml")) {
        Ok(c) => c,
        Err(_) => ShimConfig::default(),
    };
    let mut report = ApplyReport::default();

    // Orphan cleanup (minor #1): a shim whose target tool no longer probes as
    // installed is deleted (file + config entry) and reported. WSL shims are
    // exempt — their targets live inside the distro, not on Windows PATH —
    // and disabled entries are left alone (they are intact installs).
    let mut orphans: Vec<String> = Vec::new();
    for (name, entry) in &cfg.shims {
        if entry.kind == Kind::Wsl || entry.domain.starts_with("disabled:") {
            continue;
        }
        let bare = entry.target.trim_end_matches(".exe");
        if crate::detect::find_on_path(bare).is_none() {
            orphans.push(name.clone());
        }
    }
    for name in &orphans {
        let _ = std::fs::remove_file(shims.join(format!("{name}.exe")));
        cfg.shims.remove(name);
        report.removed.push(name.clone());
    }

    for c in &plan.create {
        let conflicted = plan.conflicts.iter().any(|x| x.name == c.name);
        if conflicted && !force {
            report.conflicts_reported.push(c.name.clone());
            continue;
        }
        // Final-review I3: never re-enable a disabled domain.
        if cfg
            .shims
            .get(&c.name)
            .map(|e| e.domain.starts_with("disabled:"))
            .unwrap_or(false)
        {
            report.left_disabled.push(c.name.clone());
            continue;
        }
        cfg.shims.insert(c.name.clone(), c.entry.clone());
        report.created.push(c.name.clone());
    }
    for x in &plan.conflicts {
        if !report.conflicts_reported.contains(&x.name) {
            report.conflicts_reported.push(x.name.clone());
        }
    }
    // Reshim-on-apply (v0.2): EVERY shim copy is a full copy of the current
    // binary, so apply refreshes all of them and stamps each entry's version.
    // A running shim locks its own file on Windows — skip those (they stay
    // stale and status keeps telling the user to re-run; the rest succeed).
    let version = env!("CARGO_PKG_VERSION").to_string();
    for (name, entry) in cfg.shims.iter_mut() {
        // Disabled entries keep their file as-is; the stub refuses them until
        // `enable` (final review I3).
        if entry.domain.starts_with("disabled:") {
            continue;
        }
        let dst = shims.join(format!("{name}.exe"));
        let tmp = shims.join(format!("{name}.exe.tmp"));
        if std::fs::copy(&stub, &tmp).and_then(|_| std::fs::rename(&tmp, &dst)).is_ok() {
            entry.version = version.clone();
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    cfg.write(&home.join("shims.toml")).map_err(|e| match e {
        altshim_common::CommonError::Io(io) => io,
        other => std::io::Error::new(std::io::ErrorKind::InvalidData, other.to_string()),
    })?;

    if plan.path_missing {
        let dir = shims.display();
        report.path_message = Some(format!(
            "the shim dir is not on PATH — add it (altshim never edits PATH itself):\n\
             PowerShell: [Environment]::SetEnvironmentVariable(\"Path\", [Environment]::GetEnvironmentVariable(\"Path\", \"User\") + \";{dir}\", \"User\")\n\
             cmd:        setx PATH \"%PATH%;{dir}\""
        ));
    }
    Ok(report)
}
