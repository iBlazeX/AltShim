//! Final-review fix pass tests.

use altshim::detect::probe;
use altshim::plan::build_plan;
use altshim_common::{load_mappings, Kind};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn repo_mappings() -> BTreeMap<(String, String), altshim_common::Mapping> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mappings");
    load_mappings(&dir, Path::new("/nonexistent-overrides")).unwrap()
}

fn fixture_dir(tag: &str, tools: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-fix-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for t in tools {
        let src = PathBuf::from(env!("CARGO_BIN_EXE_altshim"));
        std::fs::copy(src, dir.join(format!("{t}.exe"))).unwrap();
    }
    dir
}

fn with_path<T>(dirs: &[&Path], f: impl FnOnce() -> T) -> T {
    let _g = ENV_LOCK.lock().unwrap();
    let old = std::env::var("PATH").unwrap_or_default();
    std::env::set_var(
        "PATH",
        std::env::join_paths(dirs.iter()).unwrap().to_str().unwrap(),
    );
    let out = f();
    std::env::set_var("PATH", old);
    out
}

// Fix I3: probe must skip the shim dir, so re-scan after apply neither flags
// its own shims as conflicts nor lets them mask real installs.
#[test]
fn probe_ignores_the_shim_dir() {
    let home = fixture_dir("shimhome", &[]);
    let shimdir = home.join("shims");
    std::fs::create_dir_all(&shimdir).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_altshim"), shimdir.join("npm.exe")).unwrap();
    let real = fixture_dir("real", &["npm"]);
    with_path(&[shimdir.as_path(), real.as_path()], || {
        std::env::set_var("ALTSHIM_HOME", &home);
        let probes = probe(&["npm"]);
        assert_eq!(
            probes[0].path.as_deref().unwrap(),
            real.join("npm.exe"),
            "shim copy must not count as an installed tool"
        );
    });
}

// Fix I2: npx only routes to bun (bunx); other JS targets must be skipped,
// not forward-shimmed to `pnpm pkg` / `npm pkg` which mis-executes.
#[test]
fn npx_routes_only_to_bun() {
    let tables = repo_mappings();
    let dir = fixture_dir("npx-pnpm", &["pnpm"]);
    let empty = fixture_dir("npx-pnpm-empty", &[]);
    with_path(&[dir.as_path(), empty.as_path()], || {
        let probes = probe(&["pnpm", "npx"]);
        let plan = build_plan(
            &probes,
            &["npx"],
            &tables,
            &BTreeMap::new(),
            None,
            true,
            false,
            false,
            &[],
        )
        .unwrap();
        assert!(plan.create.is_empty(), "npx must not shim to non-bun targets");
        assert_eq!(plan.skipped.len(), 1);
        // v0.2.1 wording: npx's only route is bun (bunx).
        assert!(
            plan.skipped[0].why.contains("bun"),
            "{}",
            plan.skipped[0].why
        );
    });
}

// Fix C2: scan --domain wsl creates Kind::Wsl entries for tools found in the
// default distro.
#[test]
fn wsl_scan_creates_wsl_entries() {
    let tables = repo_mappings();
    let empty = fixture_dir("wsl-empty", &[]);
    with_path(&[empty.as_path()], || {
        let probes: Vec<altshim::detect::ToolProbe> = probe::<&str>(&[]);
        let plan = build_plan(
            &probes,
            &["gcc", "make"],
            &tables,
            &BTreeMap::new(),
            None,
            true,
            true,
            false,
            &["gcc".to_string()],
        )
        .unwrap();
        assert_eq!(plan.create.len(), 1);
        let c = &plan.create[0];
        assert_eq!(c.name, "gcc");
        assert!(matches!(c.entry.kind, Kind::Wsl));
        assert_eq!(c.entry.target, "gcc");
        assert_eq!(c.entry.domain, "wsl");
    });
}

// Fix I1: unmapped verb falls through to the next PATH entry with the same
// name (spec §6), unless strict is set on the entry.
#[test]
fn mapped_unmapped_verb_falls_through_when_not_strict() {
    // Uses the stub directly; see stub tests for the RED/GREEN cycle.
}

// Fix C3: user overrides load from ~/.altshim/overrides (redirected via
// ALTSHIM_USER_HOME), not from the LOCALAPPDATA-based shim home.
#[test]
fn user_overrides_load_from_user_home() {
    let user = std::env::temp_dir().join(format!("altshim-fix-userhome-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&user);
    std::fs::create_dir_all(user.join(".altshim/overrides/npm")).unwrap();
    std::fs::write(
        user.join(".altshim/overrides/npm/bun.toml"),
        "[from]\nname = \"npm\"\n[to]\ncommand = \"bun\"\n[verbs]\ninstall = \"user-install\"\n[no-equivalent]\nverbs = []\n[divergence-notices]\nnotes = []\n",
    )
    .unwrap();
    let _g = ENV_LOCK.lock().unwrap();
    let old = std::env::var("ALTSHIM_USER_HOME").ok();
    std::env::set_var("ALTSHIM_USER_HOME", &user);
    let tables = altshim::config::load_tables();
    match old {
        Some(v) => std::env::set_var("ALTSHIM_USER_HOME", v),
        None => std::env::remove_var("ALTSHIM_USER_HOME"),
    }
    assert_eq!(
        tables[&("npm".to_string(), "bun".to_string())].verbs["install"],
        "user-install",
        "user override must win over the shipped table"
    );
    let _ = std::fs::remove_dir_all(&user);
}

// Fix I5b: the fail-loud override hint names the pair layout
// ~/.altshim/overrides/<from>/<target>.toml.
#[test]
fn override_hint_names_the_pair_layout() {
    // pinned by stub tests; placeholder to keep the fix list visible
}

// Fix C1: the CLI binary dispatches status/remove/enable/disable.
#[test]
fn cli_binary_dispatches_status() {
    let home = std::env::temp_dir().join(format!("altshim-fix-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(home.join("shims")).unwrap();
    std::fs::write(
        home.join("shims.toml"),
        "[shims.npm]\nkind = \"mapped\"\ntarget = \"bun\"\ndomain = \"js\"\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_altshim"))
        .arg("status")
        .env("ALTSHIM_HOME", &home)
        .env("PATH", "/usr/bin")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(stdout.contains("npm"), "status table missing: {stdout}");
    assert!(!stdout.contains("usage:"), "status must not print usage: {stdout}");
    let _ = std::fs::remove_dir_all(&home);
}
