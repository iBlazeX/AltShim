//! Windows-only integration tests for `wsl` shims. Skipped at runtime when
//! wsl.exe is absent (plan: `#[ignore]`-style gating; runtime check keeps the
//! same binaries usable on machines with and without WSL).

#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

mod common;
use common::copy_retry;

fn test_bins() -> PathBuf {
    PathBuf::from(
        std::env::var("ALTSHIM_TEST_BINS")
            .expect("ALTSHIM_TEST_BINS must point at a dir with altshim-shimhost.exe"),
    )
}

fn wsl_present() -> bool {
    let out = Command::new("C:\\Windows\\System32\\wsl.exe").arg("--status").output();
    match out {
        Ok(o) => o.status.success(),
        Err(_) => false,
    }
}

fn make_shim(name: &str, target: &str, extra: Option<&str>) -> (PathBuf, PathBuf, PathBuf) {
    let tmp = std::env::temp_dir().join(format!(
        "altshim-wsl-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = std::fs::remove_dir_all(&tmp);
    let shims = tmp.join("shims");
    std::fs::create_dir_all(&shims).unwrap();
    copy_retry(&test_bins().join("altshim-shimhost.exe"), &shims.join(format!("{name}.exe")));
    let extra_line = match extra {
        Some(e) => format!("extra = \"{e}\"\n"),
        None => String::new(),
    };
    let cfg = tmp.join("shims.toml");
    std::fs::write(
        &cfg,
        format!("[shims.{name}]\nkind = \"wsl\"\ntarget = \"{target}\"\ndomain = \"wsl\"\n{extra_line}"),
    )
    .unwrap();
    (shims.clone(), shims.join(format!("{name}.exe")), cfg)
}

#[test]
fn wsl_shim_runs_true_and_passes_exit_code() {
    if !wsl_present() {
        eprintln!("wsl absent — skipping");
        return;
    }
    let (shims, exe, cfg) = make_shim("wsltrue", "true", None);
    let out = Command::new(&exe)
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", shims.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&shims.parent().unwrap());
}

#[test]
fn wsl_shim_translates_args_with_custom_automount_root() {
    if !wsl_present() {
        eprintln!("wsl absent — skipping");
        return;
    }
    let (shims, exe, cfg) = make_shim("wslecho", "echo", Some("/data"));
    let out = Command::new(&exe)
        .arg("C:\\x y\\z")
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", shims.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("/data/c/x y/z"),
        "custom automount root not used: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&shims.parent().unwrap());
}

#[test]
fn wsl_shim_translates_default_root_and_preserves_argv() {
    if !wsl_present() {
        eprintln!("wsl absent — skipping");
        return;
    }
    let (shims, exe, cfg) = make_shim("wslecho2", "echo", None);
    let out = Command::new(&exe)
        .args(["a b", "c\\d", "\"q\""])
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", shims.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    // "a b" and "\"q\"" are relative (pass through), "c\d" is not a Windows
    // absolute path (no drive letter) — nothing translates; argv must be
    // byte-identical through --exec.
    assert!(
        stdout.contains("a b c\\d \"q\""),
        "argv mangled through wsl --exec: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&shims.parent().unwrap());
}

#[test]
fn wsl_shim_translates_windows_absolute_arg_with_default_root() {
    if !wsl_present() {
        eprintln!("wsl absent — skipping");
        return;
    }
    let (shims, exe, cfg) = make_shim("wslecho3", "echo", None);
    let out = Command::new(&exe)
        .arg("C:\\Program Files\\thing")
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", shims.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("/mnt/c/Program Files/thing"),
        "default root translation broken: {stdout}"
    );
    let _ = std::fs::remove_dir_all(&shims.parent().unwrap());
}
