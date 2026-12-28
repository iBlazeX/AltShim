//! Windows-only integration test: a shim copy whose name has no config entry
//! must exit 2 with the stale-shim message (Review Focus 5).
//! On the cross-compile host the stub lives at the baked-in CARGO_BIN_EXE path;
//! on WINDOWS-FIRE set ALTSHIM_STUB_EXE to the transferred stub.

#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

mod common;
use common::copy_retry;

fn stub_exe() -> PathBuf {
    std::env::var_os("ALTSHIM_STUB_EXE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_BIN_EXE_altshim-shimhost")))
}

#[test]
fn unknown_name_is_stale_shim_failure() {
    let tmp = std::env::temp_dir().join(format!("altshim-stale-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let exe = tmp.join("nosuchtool.exe");
    copy_retry(&stub_exe(), &exe);
    let cfg = tmp.join("shims.toml");
    std::fs::write(
        &cfg,
        "[shims.other]\nkind = \"forward\"\ntarget = \"wherever.exe\"\ndomain = \"js\"\n",
    )
    .unwrap();

    let out = Command::new(&exe)
        .arg("x")
        .env("ALTSHIM_CONFIG", &cfg)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("stale shim"), "stderr: {err}");
    assert!(err.contains("altshim scan"), "stderr: {err}");
    let _ = std::fs::remove_dir_all(&tmp);
}
