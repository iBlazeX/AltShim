//! Task 3 minor #1: orphan cleanup — apply() deletes shim files whose config
//! entry's target tool no longer probes as installed (report line
//! `removed: <name> (target gone)`). WSL entries are never orphans (their
//! targets live inside the distro, not on Windows PATH).

use altshim::apply::{apply, ApplyReport};
use altshim::plan::ScanPlan;
use altshim_common::{Kind, ShimConfig, ShimEntry};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn entry(kind: Kind, target: &str, domain: &str) -> ShimEntry {
    ShimEntry {
        kind,
        target: target.into(),
        domain: domain.into(),
        table: None,
        extra: None,
        strict: None,
        version: env!("CARGO_PKG_VERSION").into(),
    }
}

fn empty_plan() -> ScanPlan {
    ScanPlan {
        create: vec![],
        conflicts: vec![],
        skipped: vec![],
        path_missing: false,
        wsl_available: false,
    }
}

fn with_env<T>(home: &Path, dirs: &[&Path], f: impl FnOnce() -> T) -> T {
    let _g = ENV_LOCK.lock().unwrap();
    let old_home = std::env::var("ALTSHIM_HOME").ok();
    let old_path = std::env::var("PATH").ok();
    std::env::set_var("ALTSHIM_HOME", home);
    std::env::set_var(
        "PATH",
        std::env::join_paths(dirs.iter()).unwrap().to_str().unwrap(),
    );
    let out = f();
    match old_home {
        Some(h) => std::env::set_var("ALTSHIM_HOME", h),
        None => std::env::remove_var("ALTSHIM_HOME"),
    }
    match old_path {
        Some(p) => std::env::set_var("PATH", p),
        None => std::env::remove_var("PATH"),
    }
    out
}

fn fixture(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-minor1-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("shims")).unwrap();
    dir
}

#[test]
fn apply_removes_orphans_but_keeps_live_targets_and_wsl() {
    let home = fixture("orphans");
    let stub = home.join("the-real-altshim.exe");
    std::fs::write(&stub, b"x").unwrap();

    // npm's target (bun.exe) is nowhere on PATH → orphan.
    // yarn's target (keep.exe) exists on PATH → kept.
    // gcc is a WSL shim — its target lives inside the distro → never an orphan.
    let cfg: ShimConfig = ShimConfig {
        shims: [
            (
                "npm".into(),
                entry(Kind::Forward, "bun.exe", "js"),
            ),
            (
                "yarn".into(),
                entry(Kind::Forward, "keep.exe", "js"),
            ),
            ("gcc".into(), entry(Kind::Wsl, "gcc", "wsl")),
        ]
        .into_iter()
        .collect(),
        ..Default::default()
    };
    cfg.write(&home.join("shims.toml")).unwrap();
    for n in ["npm", "yarn", "gcc"] {
        std::fs::write(home.join(format!("shims/{n}.exe")), b"x").unwrap();
    }

    // A PATH dir containing keep.exe only.
    let path_dir = fixture("pathdir");
    std::fs::write(path_dir.join("keep.exe"), b"x").unwrap();

    let report: ApplyReport = with_env(&home, &[path_dir.as_path()], || {
        apply(&empty_plan(), false).unwrap()
    });

    assert_eq!(report.removed, ["npm"], "report: {:?}", report.removed);
    assert!(!home.join("shims/npm.exe").exists(), "orphan file deleted");
    assert!(home.join("shims/yarn.exe").exists(), "live target kept");
    assert!(home.join("shims/gcc.exe").exists(), "wsl shim kept");
    let cfg = ShimConfig::load(&home.join("shims.toml")).unwrap();
    assert!(!cfg.shims.contains_key("npm"), "orphan entry removed");
    assert!(cfg.shims.contains_key("yarn") && cfg.shims.contains_key("gcc"));
}
