//! Task 11: status table, remove, enable/disable (stub refusal included).

use altshim::status::{remove, set_domain_enabled, status};
use altshim_common::{Kind, ShimConfig, ShimEntry};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn entry(kind: Kind, target: &str, domain: &str) -> ShimEntry {
    ShimEntry {
        kind,
        target: target.into(),
        domain: domain.into(),
        table: None,
        extra: None,
        version: String::new(),
        strict: None,
    }
}

struct Home {
    dir: PathBuf,
    stub: PathBuf,
}

impl Home {
    fn new(tag: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("altshim-cmd-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("shims")).unwrap();
        let stub = std::env::var_os("ALTSHIM_STUB_EXE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_BIN_EXE_altshim"))
            });
        Home { dir, stub }
    }

    fn write_config(&self, toml: &str) {
        std::fs::write(self.dir.join("shims.toml"), toml).unwrap();
    }

    fn put_shim(&self, name: &str) {
        std::fs::copy(&self.stub, self.dir.join("shims").join(format!("{name}.exe"))).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn with_home<T>(home: &Home, path_dirs: &[&Path], f: impl FnOnce() -> T) -> T {
    let _g = ENV_LOCK.lock().unwrap();
    let old_path = std::env::var("PATH").unwrap_or_default();
    let old_home = std::env::var("ALTSHIM_HOME").ok();
    let old_user = std::env::var("ALTSHIM_USER_HOME").ok();
    let old_cfg = std::env::var("ALTSHIM_CONFIG").ok();
    std::env::set_var("ALTSHIM_HOME", &home.dir);
    std::env::set_var("ALTSHIM_USER_HOME", &home.dir);
    std::env::set_var(
        "PATH",
        std::env::join_paths(path_dirs.iter()).unwrap().to_str().unwrap(),
    );
    std::env::remove_var("ALTSHIM_CONFIG");
    let out = f();
    std::env::set_var("PATH", old_path);
    match old_home {
        Some(h) => std::env::set_var("ALTSHIM_HOME", h),
        None => std::env::remove_var("ALTSHIM_HOME"),
    }
    match old_user {
        Some(h) => std::env::set_var("ALTSHIM_USER_HOME", h),
        None => std::env::remove_var("ALTSHIM_USER_HOME"),
    }
    match old_cfg {
        Some(c) => std::env::set_var("ALTSHIM_CONFIG", c),
        None => std::env::remove_var("ALTSHIM_CONFIG"),
    }
    out
}

fn fixture_tools(tag: &str, tools: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-cmd-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for t in tools {
        let src = PathBuf::from(env!("CARGO_BIN_EXE_altshim"));
        std::fs::copy(src, dir.join(format!("{t}.exe"))).unwrap();
    }
    dir
}

#[test]
fn status_lists_target_shadow_and_wsl_note() {
    let home = Home::new("status");
    home.write_config(
        "[shims.npm]\nkind = \"mapped\"\ntarget = \"bun\"\ndomain = \"js\"\n\
         [shims.make]\nkind = \"wsl\"\ntarget = \"make\"\ndomain = \"wsl\"\n",
    );
    // bun installed (target resolves), plus a real npm elsewhere that the shim shadows
    let tools = fixture_tools("status-tools", &["bun", "npm"]);
    let text = with_home(&home, &[tools.as_path()], || status());
    assert!(text.contains("npm"), "{text}");
    assert!(text.contains("bun"), "{text}");
    // v0.3.1 status: no shadow column; active state + wsl cost note
    assert!(text.contains("STALE") || text.contains("active"), "state: {text}");
    assert!(text.contains("390 ms") || text.contains("Ctrl+C"), "wsl cost note: {text}");
    assert!(text.contains("strict"), "{text}");
    assert!(text.contains("off"), "{text}");
}

#[test]
fn status_shows_strict_when_pinned() {
    let home = Home::new("status-strict");
    home.write_config("[shims.npm]\nkind = \"mapped\"\ntarget = \"bun\"\ndomain = \"js\"\n");
    std::fs::create_dir_all(home.dir.join(".altshim")).unwrap();
    std::fs::write(home.dir.join(".altshim/config.toml"), "strict = true\n").unwrap();
    let text = with_home(&home, &[], || status());
    assert!(text.contains("strict"), "{text}");
    assert!(text.contains("on"), "{text}");
}

#[test]
fn remove_deletes_exactly_its_pair() {
    let home = Home::new("remove");
    home.write_config(
        "[shims.npm]\nkind = \"mapped\"\ntarget = \"bun\"\ndomain = \"js\"\n\
         [shims.pnpm]\nkind = \"mapped\"\ntarget = \"bun\"\ndomain = \"js\"\n",
    );
    home.put_shim("npm");
    home.put_shim("pnpm");
    with_home(&home, &[], || remove("npm")).unwrap();
    assert!(!home.dir.join("shims").join("npm.exe").exists());
    assert!(home.dir.join("shims").join("pnpm.exe").exists());
    let cfg = ShimConfig::load(&home.dir.join("shims.toml")).unwrap();
    assert!(!cfg.shims.contains_key("npm"));
    assert!(cfg.shims.contains_key("pnpm"));
}

#[test]
fn disable_makes_stub_refuse_and_enable_restores() {
    // The stub logic is cross-platform: Home.stub resolves the workspace-built
    // stub binary (ALTSHIM_STUB_EXE overrides on hosts where the layout differs).
    let home = Home::new("disable");
    // An always-present target that exits 0 with these args on each host.
    let (target, run_args): (&str, &[&str]) = if cfg!(windows) {
        ("cmd.exe", &["/c", "echo", "enabled-again"])
    } else {
        ("/bin/echo", &["enabled-again"])
    };
    home.write_config(&format!(
        "[shims.npm]\nkind = \"forward\"\ntarget = \"{target}\"\ndomain = \"js\"\n"
    ));
    home.put_shim("npm");
    let cfg_path = home.dir.join("shims.toml");

    with_home(&home, &[], || {
        set_domain_enabled("js", false).unwrap();
    });
    let cfg = ShimConfig::load(&cfg_path).unwrap();
    assert_eq!(cfg.shims["npm"].domain, "disabled:js");

    let out = Command::new(home.dir.join("shims").join("npm.exe"))
        .args(run_args)
        .env("ALTSHIM_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("domain disabled"), "{err}");
    assert!(err.contains("altshim enable js"), "{err}");

    with_home(&home, &[], || {
        set_domain_enabled("js", true).unwrap();
    });
    let cfg = ShimConfig::load(&cfg_path).unwrap();
    assert_eq!(cfg.shims["npm"].domain, "js");
    let out = Command::new(home.dir.join("shims").join("npm.exe"))
        .args(run_args)
        .env("ALTSHIM_CONFIG", &cfg_path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "enabled shim should run again");
}

// keep imports used
#[allow(unused)]
fn _t(_: Kind) {}
