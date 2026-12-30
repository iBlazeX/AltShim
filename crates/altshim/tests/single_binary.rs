// v0.2 Task 1: single-binary role dispatch. One exe acts as CLI when named
// altshim(.exe) and as a shim interpreter under any other name.
#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

fn built_exe() -> PathBuf {
    // ALTSHIM_TEST_BINS points at a dir containing altshim.exe (cross-build
    // hosts stage it there); CI and local builds have it as a sibling.
    std::env::var_os("ALTSHIM_TEST_BINS")
        .map(|b| PathBuf::from(b).join("altshim.exe"))
        .unwrap_or_else(|| {
            std::env::current_exe()
                .unwrap()
                .parent()
                .unwrap()
                .join("altshim.exe")
        })
}

fn stage(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-single-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn shim_named_copy_behaves_as_shim() {
    let dir = stage("shim");
    let exe = dir.join("npm.exe");
    std::fs::copy(built_exe(), &exe).unwrap();
    // An entry for a DIFFERENT shim name: running as npm.exe = stale shim.
    let cfg = dir.join("shims.toml");
    std::fs::write(
        &cfg,
        "[shims.other]\nkind = \"forward\"\ntarget = \"where.exe\"\ndomain = \"js\"\n",
    )
    .unwrap();
    let out = Command::new(&exe)
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", dir.display().to_string())
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("stale shim"),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn altshim_named_copy_dispatches_cli() {
    let dir = stage("cli");
    let exe = dir.join("altshim.exe");
    std::fs::copy(built_exe(), &exe).unwrap();
    let out = Command::new(&exe)
        .arg("status")
        .env("ALTSHIM_HOME", &dir)
        .env("ALTSHIM_USER_HOME", &dir)
        .env_remove("ALTSHIM_CONFIG")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.trim().is_empty(), "CLI status printed nothing");
}

#[test]
fn uppercase_exe_name_dispatches_cli() {
    let dir = stage("upper");
    let exe = dir.join("ALTSHIM.EXE");
    std::fs::copy(built_exe(), &exe).unwrap();
    let out = Command::new(&exe)
        .arg("status")
        .env("ALTSHIM_HOME", &dir)
        .env("ALTSHIM_USER_HOME", &dir)
        .env_remove("ALTSHIM_CONFIG")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
