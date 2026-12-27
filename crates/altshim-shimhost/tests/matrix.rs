//! Task 12: the design-doc CreateProcess matrix as executable assertions
//! (Review Focus 1: argv fidelity + exit codes through every kind).
//! Requires ALTSHIM_TEST_BINS with altshim-shimhost.exe + argv-echo.exe.

#![cfg(windows)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn test_bins() -> PathBuf {
    PathBuf::from(
        std::env::var("ALTSHIM_TEST_BINS")
            .expect("ALTSHIM_TEST_BINS must point at altshim-shimhost.exe + argv-echo.exe"),
    )
}

fn fixture_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-matrix-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write_cmd_shim(dir: &Path) {
    std::fs::write(dir.join("shimcmd.cmd"), "@echo off\r\nexit /b 7\r\n").unwrap();
}

fn write_exe_shim(dir: &Path, stub: bool) -> PathBuf {
    let src = if stub {
        test_bins().join("altshim-shimhost.exe")
    } else {
        test_bins().join("argv-echo.exe")
    };
    let dst = dir.join("shimcmd.exe");
    std::fs::copy(src, dst).unwrap();
    dir.join("shimcmd.exe")
}

// Row: CreateProcess, bare name, only a .cmd present → must FAIL.
#[test]
fn createprocess_bare_cmd_does_not_resolve() {
    let dir = fixture_dir("cmd-bare");
    write_cmd_shim(&dir);
    let err = Command::new("shimcmd")
        .current_dir(&dir)
        .env("PATH", dir.display().to_string())
        .output();
    assert!(err.is_err(), "CreateProcess must not resolve bare .cmd names");
}

// Row: CreateProcess, explicit .cmd → historically FAIL (cannot exec .cmd at
// all). On recent Windows builds (observed on 10.0.26340) CreateProcess now
// launches .cmd via %COMSPEC% automatically. Either way the .exe-stub lock
// stands because the BARE-NAME row above still fails. Accept both outcomes;
// when it runs, the exit code must pass through.
#[test]
fn createprocess_explicit_cmd_behavior_is_pinned() {
    let dir = fixture_dir("cmd-explicit");
    write_cmd_shim(&dir);
    match Command::new(dir.join("shimcmd.cmd")).output() {
        Err(_) => { /* documented behavior on older builds */ }
        Ok(out) => assert_eq!(out.status.code(), Some(7), "if CreateProcess launches .cmd, exit codes must pass through"),
    }
}

// Row: cmd.exe bare .cmd → works (PATHEXT), exit code passes through.
#[test]
fn cmd_exe_runs_bare_cmd() {
    let dir = fixture_dir("cmd-cmdexe");
    write_cmd_shim(&dir);
    let out = Command::new("cmd")
        .args(["/c", "shimcmd"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7), "cmd.exe must run the .cmd and pass its exit code");
}

// Row: PowerShell bare .cmd → works (PATHEXT; the dir must be on PATH —
// PowerShell does not execute from the current directory by default).
#[test]
fn powershell_runs_bare_cmd() {
    let dir = fixture_dir("cmd-ps");
    write_cmd_shim(&dir);
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", "shimcmd; exit $LASTEXITCODE"])
        .current_dir(&dir)
        .env("PATH", dir.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
}

// Row: CreateProcess bare name with only an .exe present → resolves.
#[test]
fn createprocess_bare_exe_resolves() {
    let dir = fixture_dir("exe-bare");
    write_exe_shim(&dir, false);
    let out = Command::new("shimcmd")
        .env("PATH", dir.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
}

// Argv fidelity + exit passthrough through the stub's forward kind, launched
// by bare name exactly like a real shim invocation.
#[test]
fn matrix_forward_argv_fidelity_and_exit_code() {
    let dir = fixture_dir("matrix-forward");
    let shims = dir.join("shims");
    let other = dir.join("other");
    std::fs::create_dir_all(&shims).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    std::fs::copy(test_bins().join("altshim-shimhost.exe"), shims.join("shimfwd.exe")).unwrap();
    std::fs::copy(test_bins().join("argv-echo.exe"), other.join("echotarget.exe")).unwrap();
    let cfg = dir.join("shims.toml");
    std::fs::write(
        &cfg,
        "[shims.shimfwd]\nkind = \"forward\"\ntarget = \"echotarget.exe\"\ndomain = \"js\"\n",
    )
    .unwrap();
    let out = Command::new(shims.join("shimfwd.exe"))
        .args(["a b", "c\\d", "\"q\""])
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", format!("{};{}", shims.display(), other.display()))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "a b|c\\d|\"q\"");
}

// Argv fidelity through the mapped kind (flags verbatim after verb remap).
#[test]
fn matrix_mapped_argv_fidelity() {
    let dir = fixture_dir("matrix-mapped");
    let shims = dir.join("shims");
    let other = dir.join("other");
    std::fs::create_dir_all(&shims).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    std::fs::copy(test_bins().join("altshim-shimhost.exe"), shims.join("npm.exe")).unwrap();
    std::fs::copy(test_bins().join("argv-echo.exe"), other.join("argv-echo.exe")).unwrap();
    let table = "[from]\nname = \"npm\"\n[to]\ncommand = \"bun\"\n[verbs]\ninstall = \"install\"\n[no-equivalent]\nverbs = [\"config\"]\n[divergence-notices]\nnotes = []\n";
    let cfg = dir.join("shims.toml");
    std::fs::write(
        &cfg,
        format!("[shims.npm]\nkind = \"mapped\"\ntarget = \"argv-echo.exe\"\ndomain = \"js\"\ntable = '''\n{table}'''\n"),
    )
    .unwrap();
    let out = Command::new(shims.join("npm.exe"))
        .args(["install", "--save-dev", "a b", "c\\d"])
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", format!("{};{}", shims.display(), other.display()))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "install|--save-dev|a b|c\\d");
}

// WSL kind argv fidelity (requires WSL; skipped when absent).
#[test]
fn matrix_wsl_argv_fidelity() {
    let probe = Command::new("C:\\Windows\\System32\\wsl.exe").arg("--status").output();
    if !matches!(probe, Ok(ref o) if o.status.success()) {
        eprintln!("wsl absent — skipping");
        return;
    }
    // --status succeeds even with no distro installed (CI runners); require one.
    let distros = Command::new("C:\\Windows\\System32\\wsl.exe")
        .arg("--list")
        .arg("--quiet")
        .output();
    // wsl.exe prints UTF-16LE; lossy-decode and look for any distro name.
    let has_distro = matches!(distros, Ok(ref o) if {
        let units: Vec<u16> = o
            .stdout
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]))
            .collect();
        String::from_utf16_lossy(&units)
            .chars()
            .any(|c| c.is_alphabetic())
    });
    if !has_distro {
        eprintln!("wsl present but no distro installed — skipping");
        return;
    }
    let dir = fixture_dir("matrix-wsl");
    let shims = dir.join("shims");
    std::fs::create_dir_all(&shims).unwrap();
    std::fs::copy(test_bins().join("altshim-shimhost.exe"), shims.join("wslecho.exe")).unwrap();
    let cfg = dir.join("shims.toml");
    std::fs::write(
        &cfg,
        "[shims.wslecho]\nkind = \"wsl\"\ntarget = \"echo\"\ndomain = \"wsl\"\n",
    )
    .unwrap();
    let out = Command::new(shims.join("wslecho.exe"))
        .args(["a b", "c\\d", "\"q\""])
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", shims.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("a b c\\d \"q\""), "argv mangled: {stdout}");
}
