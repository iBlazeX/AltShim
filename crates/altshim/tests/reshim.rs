//! Task 2: reshim-on-apply — apply() refreshes EVERY shim copy (not just new
//! creates), stamps `version` into each entry, and status flags stale rows.
//! Lib-level tests: they run on any host (ALTSHIM_STUB_EXE redirects the copy
//! source; the real single-binary behavior is covered by the Windows suites).

use altshim::apply::apply;
use altshim::plan::ScanPlan;
use altshim_common::{Kind, ShimConfig, ShimEntry};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn entry(kind: Kind, target: &str, domain: &str, version: &str) -> ShimEntry {
    ShimEntry {
        kind,
        target: target.into(),
        domain: domain.into(),
        table: None,
        extra: None,
        strict: None,
        version: version.into(),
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

fn write_config(home: &Path, toml: &str) {
    std::fs::write(home.join("shims.toml"), toml).unwrap();
}

fn load_config(home: &Path) -> ShimConfig {
    ShimConfig::load(&home.join("shims.toml")).unwrap()
}

fn with_home<T>(home: &Path, stub: &Path, path_dir: &Path, f: impl FnOnce() -> T) -> T {
    let _g = ENV_LOCK.lock().unwrap();
    let old_home = std::env::var("ALTSHIM_HOME").ok();
    let old_stub = std::env::var("ALTSHIM_STUB_EXE").ok();
    let old_path = std::env::var("PATH").ok();
    std::env::set_var("ALTSHIM_HOME", home);
    std::env::set_var("ALTSHIM_STUB_EXE", stub);
    // The fixtures model a real install: the target tool IS on PATH (a real
    // v0.1.0 shim only exists because its target was installed).
    std::env::set_var(
        "PATH",
        std::env::join_paths([path_dir, Path::new("/usr/bin")])
            .unwrap()
            .to_str()
            .unwrap(),
    );
    let out = f();
    match old_home {
        Some(h) => std::env::set_var("ALTSHIM_HOME", h),
        None => std::env::remove_var("ALTSHIM_HOME"),
    }
    match old_stub {
        Some(s) => std::env::set_var("ALTSHIM_STUB_EXE", s),
        None => std::env::remove_var("ALTSHIM_STUB_EXE"),
    }
    match old_path {
        Some(p) => std::env::set_var("PATH", p),
        None => std::env::remove_var("PATH"),
    }
    out
}

fn fixture(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-reshim-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("shims")).unwrap();
    dir
}

// v0.1.0-style install: entry without a `version` key, shim file replaced by
// garbage. First `scan --apply` of the new build must restore the copy (it is
// a full copy of the running binary) and stamp the version.
#[test]
fn reshim_restores_garbage_and_stamps_version() {
    let home = fixture("garbage");
    let stub = home.join("the-real-altshim.exe");
    std::fs::write(&stub, b"ALTSHIM-BINARY-BYTES").unwrap();
    let path_dir = fixture("pathdir-garbage");
    std::fs::write(path_dir.join("bun.exe"), b"x").unwrap();
    write_config(
        &home,
        "[shims.npm]\nkind = \"forward\"\ntarget = \"bun.exe\"\ndomain = \"js\"\n",
    );
    let shim_file = home.join("shims/npm.exe");
    std::fs::write(&shim_file, b"garbage-from-an-old-build").unwrap();

    with_home(&home, &stub, &path_dir, || {
        apply(&empty_plan(), false).unwrap();
    });

    let restored = std::fs::read(&shim_file).unwrap();
    assert_eq!(restored, b"ALTSHIM-BINARY-BYTES", "shim copy must be refreshed");
    let cfg = load_config(&home);
    assert_eq!(cfg.shims["npm"].version, VERSION, "entry must be version-stamped");
}

// status: an entry whose version differs from the running binary is flagged
// STALE with the fix command, and the summary counts `N of M shims stale`.
#[test]
fn status_flags_stale_entries_and_counts() {
    let home = fixture("status");
    let stub = home.join("the-real-altshim.exe");
    std::fs::write(&stub, b"x").unwrap();
    let path_dir = fixture("pathdir-status");
    std::fs::write(path_dir.join("bun.exe"), b"x").unwrap();
    write_config(
        &home,
        &format!(
            "[shims.npm]\nkind = \"forward\"\ntarget = \"bun.exe\"\ndomain = \"js\"\nversion = \"0.0.1\"\n\
             [shims.pnpm]\nkind = \"forward\"\ntarget = \"bun.exe\"\ndomain = \"js\"\nversion = \"{VERSION}\"\n"
        ),
    );

    let out = with_home(&home, &stub, &path_dir, || altshim::status::status());
    assert!(out.contains("STALE"), "out: {out}");
    assert!(out.contains("1 of 2 shims stale"), "out: {out}");

    // After a reshim nothing is stale.
    with_home(&home, &stub, &path_dir, || {
        apply(&empty_plan(), false).unwrap();
        let out = altshim::status::status();
        // v0.3.1: the stale-count line only appears when something IS stale.
        assert!(!out.contains("shims stale"), "out: {out}");
        assert!(!out.contains("STALE"), "out: {out}");
    });
}

// A manually-downgraded install (entry says old version) is stale even though
// the file content happens to match — version is the source of truth.
#[test]
fn downgraded_entry_is_stale_until_reshim() {
    let home = fixture("downgraded");
    let stub = home.join("the-real-altshim.exe");
    std::fs::write(&stub, b"x").unwrap();
    let path_dir = fixture("pathdir-downgraded");
    std::fs::write(path_dir.join("bun.exe"), b"x").unwrap();
    write_config(
        &home,
        &format!(
            "[shims.yarn]\nkind = \"forward\"\ntarget = \"bun.exe\"\ndomain = \"js\"\nversion = \"0.0.9\"\n"
        ),
    );
    std::fs::write(home.join("shims/yarn.exe"), b"x").unwrap();

    let out = with_home(&home, &stub, &path_dir, || altshim::status::status());
    assert!(out.contains("yarn"), "out: {out}");
    assert!(out.contains("STALE"), "out: {out}");

    with_home(&home, &stub, &path_dir, || {
        apply(&empty_plan(), false).unwrap();
        let cfg = load_config(&home);
        assert_eq!(cfg.shims["yarn"].version, VERSION);
    });
}

// Final-review I1: a create destination that cannot be written (a running
// shim locks its file on Windows; here a directory stands in for the lock)
// must not abort the whole apply — the entry still lands in the config and
// the file copy is skipped like any other locked shim.
#[test]
fn apply_survives_a_locked_create_destination() {
    let home = fixture("locked-create");
    let stub = home.join("the-real-altshim.exe");
    std::fs::write(&stub, b"stub").unwrap();
    let path_dir = fixture("pathdir-locked");
    std::fs::write(path_dir.join("bun.exe"), b"x").unwrap();
    // A directory where npm.exe would be copied = unwritable destination.
    std::fs::create_dir_all(home.join("shims/npm.exe")).unwrap();

    let plan = ScanPlan {
        create: vec![altshim::plan::CreateEntry {
            name: "npm".into(),
            entry: entry(Kind::Forward, "bun.exe", "js", VERSION),
        }],
        conflicts: vec![],
        skipped: vec![],
        path_missing: false,
        wsl_available: false,
    };
    let report = with_home(&home, &stub, &path_dir, || apply(&plan, false).unwrap());
    assert_eq!(report.created, ["npm"]);
    let cfg = load_config(&home);
    assert_eq!(cfg.shims["npm"].version, VERSION, "config still stamped");
}

// Final-review I3: scan --apply must never re-enable a domain the user
// disabled — the create loop keeps the disabled entry and the refresh loop
// leaves its file alone.
#[test]
fn apply_never_reenables_a_disabled_domain() {
    let home = fixture("disabled-preserve");
    let stub = home.join("the-real-altshim.exe");
    std::fs::write(&stub, b"stub").unwrap();
    let path_dir = fixture("pathdir-disabled");
    std::fs::write(path_dir.join("bun.exe"), b"x").unwrap();
    write_config(
        &home,
        "[shims.npm]\nkind = \"forward\"\ntarget = \"bun.exe\"\ndomain = \"disabled:js\"\nversion = \"0.1.0\"\n",
    );
    let shim_file = home.join("shims/npm.exe");
    std::fs::write(&shim_file, b"old-disabled-binary").unwrap();

    let plan = ScanPlan {
        create: vec![altshim::plan::CreateEntry {
            name: "npm".into(),
            entry: entry(Kind::Forward, "bun.exe", "js", VERSION),
        }],
        conflicts: vec![],
        skipped: vec![],
        path_missing: false,
        wsl_available: false,
    };
    let report = with_home(&home, &stub, &path_dir, || apply(&plan, false).unwrap());
    assert_eq!(report.left_disabled, ["npm"], "report: {:?}", report.left_disabled);
    let cfg = load_config(&home);
    assert_eq!(cfg.shims["npm"].domain, "disabled:js", "must stay disabled");
    assert_eq!(
        std::fs::read(&shim_file).unwrap(),
        b"old-disabled-binary",
        "disabled shim file must not be refreshed"
    );
}
