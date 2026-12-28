//! Windows-only integration tests for the `mapped` kind: verb remap with
//! flags passing verbatim, loud failure on unmapped/no-equivalent verbs,
//! to_prefix argv shape, and once-only divergence notices.

#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

mod common;
use common::copy_retry;

fn test_bins() -> PathBuf {
    PathBuf::from(
        std::env::var("ALTSHIM_TEST_BINS")
            .expect("ALTSHIM_TEST_BINS must point at a dir with altshim-shimhost.exe + argv-echo.exe"),
    )
}

// A mapping table embedded inline in the shims.toml entry (stub stays
// self-contained: one config file, design §2).
fn npm_bun_table() -> &'static str {
    "[from]\nname = \"npm\"\n[to]\ncommand = \"bun\"\n\
     [verbs]\ninstall = \"install\"\n\"global add\" = \"add -g\"\n\
     [no-equivalent]\nverbs = [\"config\", \"token\"]\n\
     [divergence-notices]\nnotes = [\"bun skips dependency lifecycle scripts unless trustedDependencies is set\"]\n"
}

fn pip_uv_table() -> &'static str {
    "[from]\nname = \"pip\"\n[to]\ncommand = \"uv\"\nprefix = \"pip\"\n\
     [verbs]\ninstall = \"install\"\n[no-equivalent]\nverbs = [\"search\"]\n\
     [divergence-notices]\nnotes = []\n"
}

struct Shim {
    dir: PathBuf,
    cfg: PathBuf,
    notices: PathBuf,
    exe: PathBuf,
}

impl Shim {
    fn new(name: &str, table: &str) -> Shim {
        let bins = test_bins();
        let tmp = std::env::temp_dir().join(format!(
            "altshim-mapped-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let shims = tmp.join("shims");
        std::fs::create_dir_all(&shims).unwrap();
        copy_retry(&bins.join("altshim-shimhost.exe"), &shims.join(format!("{name}.exe")));
        let cfg = tmp.join("shims.toml");
        std::fs::write(
            &cfg,
            format!(
                "[shims.{name}]\nkind = \"mapped\"\ntarget = \"argv-echo.exe\"\ndomain = \"js\"\ntable = '''\n{table}'''\n"
            ),
        )
        .unwrap();
        Shim {
            dir: shims.clone(),
            cfg,
            notices: tmp.join("notices.json"),
            exe: shims.join(format!("{name}.exe")),
        }
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(&self.exe)
            .args(args)
            .env("ALTSHIM_CONFIG", &self.cfg)
            .env("ALTSHIM_NOTICES", &self.notices)
            .env("PATH", format!("{};{}", self.dir.display(), test_bins().display()))
            .env_remove("ALTSHIM_QUIET")
            .output()
            .unwrap()
    }
}

impl Drop for Shim {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.cfg.parent().unwrap());
    }
}

#[test]
fn mapped_remaps_verb_and_passes_flags_verbatim() {
    let shim = Shim::new("npm", npm_bun_table());
    let out = shim.run(&["install", "--save-dev", "x"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "install|--save-dev|x");
}

#[test]
fn mapped_handles_two_word_verbs() {
    let shim = Shim::new("npm", npm_bun_table());
    let out = shim.run(&["global", "add", "left-pad"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "add|-g|left-pad");
}

#[test]
fn mapped_no_equivalent_verb_fails_loud_without_running() {
    let shim = Shim::new("npm", npm_bun_table());
    let out = shim.run(&["config", "get"]);
    assert_eq!(out.status.code(), Some(2), "stdout: {}", String::from_utf8_lossy(&out.stdout));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no bun equivalent"), "stderr: {stderr}");
    assert!(stderr.contains("overrides/npm/bun.toml"), "stderr: {stderr}");
    assert!(out.stdout.is_empty(), "helper must not be executed");
}

#[test]
fn mapped_unknown_verb_also_fails_loud() {
    let shim = Shim::new("npm", npm_bun_table());
    let out = shim.run(&["frobnicate", "x"]);
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("no bun equivalent"), "stderr: {stderr}");
    assert!(out.stdout.is_empty());
}

#[test]
fn mapped_to_prefix_inserts_prefix() {
    let shim = Shim::new("pip", pip_uv_table());
    let out = shim.run(&["install", "ruff"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "pip|install|ruff");
}

#[test]
fn divergence_notices_print_once_and_respect_quiet() {
    // First run: notice printed, recorded.
    let shim = Shim::new("npm", npm_bun_table());
    let out = shim.run(&["install"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("[divergence-notices]"), "stderr: {stderr}");
    assert!(shim.notices.exists(), "notices state file must be written");

    // Second run with the same state file: suppressed.
    let out = shim.run(&["install"]);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("[divergence-notices]"), "stderr: {stderr}");

    // ALTSHIM_QUIET=1 suppresses even on a fresh state file.
    std::fs::remove_file(&shim.notices).unwrap();
    let out = Command::new(&shim.exe)
        .args(["install"])
        .env("ALTSHIM_CONFIG", &shim.cfg)
        .env("ALTSHIM_NOTICES", &shim.notices)
        .env("PATH", format!("{};{}", shim.dir.display(), test_bins().display()))
        .env("ALTSHIM_QUIET", "1")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!stderr.contains("[divergence-notices]"), "stderr: {stderr}");
    assert!(!shim.notices.exists(), "quiet runs must not write notices state");
}
