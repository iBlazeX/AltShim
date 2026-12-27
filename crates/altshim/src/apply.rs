use crate::plan::ScanPlan;
use altshim_common::ShimConfig;
use std::path::PathBuf;

#[derive(Debug, Default)]
pub struct ApplyReport {
    pub created: Vec<String>,
    pub conflicts_reported: Vec<String>,
    pub path_message: Option<String>,
}

fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("ALTSHIM_HOME") {
        return PathBuf::from(h);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("altshim")
}

fn stub_source() -> PathBuf {
    if let Some(s) = std::env::var_os("ALTSHIM_STUB_EXE") {
        return PathBuf::from(s);
    }
    let exe = std::env::current_exe().ok();
    exe.and_then(|d| d.parent().map(|p| p.join("altshim-shimhost.exe")))
        .unwrap_or_else(|| PathBuf::from("altshim-shimhost.exe"))
}

// Copies the stub per create entry, merges entries into shims.toml, and
// reports PATH guidance. Never edits PATH itself (spec §6).
pub fn apply(plan: &ScanPlan, force: bool) -> std::io::Result<ApplyReport> {
    let home = home_dir();
    let shims = home.join("shims");
    std::fs::create_dir_all(&shims)?;
    let stub = stub_source();
    let mut cfg = match ShimConfig::load(&home.join("shims.toml")) {
        Ok(c) => c,
        Err(_) => ShimConfig::default(),
    };
    let mut report = ApplyReport::default();

    for c in &plan.create {
        let conflicted = plan.conflicts.iter().any(|x| x.name == c.name);
        if conflicted && !force {
            report.conflicts_reported.push(c.name.clone());
            continue;
        }
        let dst = shims.join(format!("{}.exe", c.name));
        std::fs::copy(&stub, &dst)?;
        cfg.shims.insert(c.name.clone(), c.entry.clone());
        report.created.push(c.name.clone());
    }
    for x in &plan.conflicts {
        if !report.conflicts_reported.contains(&x.name) {
            report.conflicts_reported.push(x.name.clone());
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
