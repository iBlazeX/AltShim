//! Task 10: apply() writes stub copies + config, honors conflicts/--force,
//! and reports the PATH snippet (ALTSHIM_HOME redirected to temp).

use altshim::apply::{apply, ApplyReport};
use altshim::detect::probe;
use altshim::plan::build_plan;
use altshim_common::{load_mappings, ShimConfig};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn repo_mappings() -> std::collections::BTreeMap<(String, String), altshim_common::Mapping> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mappings");
    load_mappings(&dir, Path::new("/nonexistent-overrides")).unwrap()
}

fn fixture_dir(tag: &str, tools: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-apply-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for t in tools {
        let src = PathBuf::from(env!("CARGO_BIN_EXE_altshim"));
        std::fs::copy(src, dir.join(format!("{t}.exe"))).unwrap();
    }
    dir
}

#[test]
fn apply_writes_stub_copies_and_parsable_config() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = fixture_dir("apply-bun", &["bun"]);
    let empty = fixture_dir("apply-bun-empty", &[]);
    let home = std::env::temp_dir().join(format!("altshim-apply-home-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    // fake stub source
    let stub = home.join("fake-stub.exe");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&stub, b"fake stub bytes").unwrap();

    let old_path = std::env::var("PATH").unwrap();
    std::env::set_var(
        "PATH",
        std::env::join_paths([dir.as_path(), empty.as_path()]).unwrap(),
    );
    std::env::set_var("ALTSHIM_HOME", &home);
    std::env::set_var("ALTSHIM_STUB_EXE", &stub);
    let probes = probe(&["bun", "npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"]);
    let tables = repo_mappings();
    let plan = build_plan(
        &probes,
        &["npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"],
        &tables,
        &std::collections::BTreeMap::new(),
        None,
        true,
        false,
        false,
        &[],
    )
    .unwrap();
    let report = apply(&plan, false).unwrap();
    std::env::set_var("PATH", old_path);

    // one exe copy per create entry, byte-identical to the stub source
    for c in &plan.create {
        let p = home.join(format!("{}.exe", c.name));
        assert!(p.exists(), "missing copy for {}", c.name);
        assert_eq!(std::fs::read(&p).unwrap(), b"fake stub bytes");
    }
    assert_eq!(report.created.len(), plan.create.len());
    // config parses and carries the entries
    let cfg = ShimConfig::load(&home.join("shims.toml")).unwrap();
    for c in &plan.create {
        let e = &cfg.shims[&c.name];
        assert_eq!(e.target, c.entry.target);
        assert_eq!(e.table, c.entry.table);
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn apply_without_force_never_creates_conflicted_shims() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = fixture_dir("apply-conflict", &["bun", "npm"]);
    let empty = fixture_dir("apply-conflict-empty", &[]);
    let home = std::env::temp_dir().join(format!("altshim-apply-home2-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let stub = home.join("fake-stub.exe");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&stub, b"x").unwrap();

    let old_path = std::env::var("PATH").unwrap();
    std::env::set_var(
        "PATH",
        std::env::join_paths([dir.as_path(), empty.as_path()]).unwrap(),
    );
    std::env::set_var("ALTSHIM_HOME", &home);
    std::env::set_var("ALTSHIM_STUB_EXE", &stub);
    let probes = probe(&["bun", "npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"]);
    let tables = repo_mappings();
    let plan = build_plan(
        &probes,
        &["npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"],
        &tables,
        &std::collections::BTreeMap::new(),
        Some("bun"),
        true,
        false,
        false,
        &[],
    )
    .unwrap();
    let report = apply(&plan, false).unwrap();
    std::env::set_var("PATH", old_path);

    assert!(!home.join("npm.exe").exists(), "conflicted shim must not be created");
    assert!(report.conflicts_reported.iter().any(|c| c == "npm"));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn apply_with_force_creates_conflicted_shims() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = fixture_dir("apply-force", &["bun", "npm"]);
    let empty = fixture_dir("apply-force-empty", &[]);
    let home = std::env::temp_dir().join(format!("altshim-apply-home3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let stub = home.join("fake-stub.exe");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&stub, b"x").unwrap();

    let old_path = std::env::var("PATH").unwrap();
    std::env::set_var(
        "PATH",
        std::env::join_paths([dir.as_path(), empty.as_path()]).unwrap(),
    );
    std::env::set_var("ALTSHIM_HOME", &home);
    std::env::set_var("ALTSHIM_STUB_EXE", &stub);
    let probes = probe(&["bun", "npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"]);
    let tables = repo_mappings();
    let plan = build_plan(
        &probes,
        &["npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"],
        &tables,
        &std::collections::BTreeMap::new(),
        Some("bun"),
        true,
        false,
        true,
        &[],
    )
    .unwrap();
    let report = apply(&plan, true).unwrap();
    std::env::set_var("PATH", old_path);

    assert!(home.join("npm.exe").exists(), "--force must create the conflicted shim");
    let cfg = ShimConfig::load(&home.join("shims.toml")).unwrap();
    assert!(cfg.shims.contains_key("npm"));
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn path_missing_report_contains_the_snippet() {
    let _g = ENV_LOCK.lock().unwrap();
    let dir = fixture_dir("apply-path", &["bun"]);
    let empty = fixture_dir("apply-path-empty", &[]);
    let home = std::env::temp_dir().join(format!("altshim-apply-home4-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let stub = home.join("fake-stub.exe");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::write(&stub, b"x").unwrap();

    let old_path = std::env::var("PATH").unwrap();
    std::env::set_var(
        "PATH",
        std::env::join_paths([dir.as_path(), empty.as_path()]).unwrap(),
    );
    std::env::set_var("ALTSHIM_HOME", &home);
    std::env::set_var("ALTSHIM_STUB_EXE", &stub);
    let probes = probe(&["bun", "npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"]);
    let tables = repo_mappings();
    let plan = build_plan(
        &probes,
        &["npm", "pnpm", "yarn", "npx", "pip", "virtualenv", "venv"],
        &tables,
        &std::collections::BTreeMap::new(),
        None,
        true,
        false,
        false,
        &[],
    )
    .unwrap();
    let report = apply(&plan, false).unwrap();
    std::env::set_var("PATH", old_path);

    let msg = report.path_message.expect("PATH guidance expected");
    assert!(msg.contains("setx"), "cmd snippet missing: {msg}");
    assert!(msg.contains("SetEnvironmentVariable"), "PowerShell snippet missing: {msg}");
    assert!(msg.contains("Path") && msg.contains("setx"), "snippet must reference the install dir: {msg}");
    let _ = std::fs::remove_dir_all(&home);
}
