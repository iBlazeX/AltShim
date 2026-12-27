//! Windows-only integration test: `forward` shims pass argv byte-identical,
//! pass the target's exit code through, strip their own dir from the child
//! PATH (recursion trap), and honor `--verbose` (print + still run).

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

#[test]
fn forward_passes_argv_exit_code_and_cleans_path() {
    let bins = test_bins();
    let tmp = std::env::temp_dir().join(format!("altshim-fwd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let shims = tmp.join("shims");
    let other = tmp.join("other");
    std::fs::create_dir_all(&shims).unwrap();
    std::fs::create_dir_all(&other).unwrap();

    copy_retry(&bins.join("altshim-shimhost.exe"), &shims.join("fwdtest.exe"));
    // Recursion trap: a stub copy under the target name INSIDE the shim dir.
    // If the stub fails to remove its own dir from the child PATH, the child
    // resolves this stub again (exit 2) instead of the real target (exit 7).
    copy_retry(&bins.join("altshim-shimhost.exe"), &shims.join("recursion-test.exe"));
    copy_retry(&bins.join("argv-echo.exe"), &other.join("recursion-test.exe"));

    let cfg = tmp.join("shims.toml");
    std::fs::write(
        &cfg,
        "[shims.fwdtest]\nkind = \"forward\"\ntarget = \"recursion-test.exe\"\ndomain = \"js\"\n",
    )
    .unwrap();

    let out = Command::new(shims.join("fwdtest.exe"))
        .args(["--verbose", "a b", "c\\d", "\"q\""])
        .env("ALTSHIM_CONFIG", &cfg)
        .env("PATH", format!("{};{}", shims.display(), other.display()))
        .output()
        .unwrap();

    assert_eq!(
        out.status.code(),
        Some(7),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        stdout.trim_end_matches(['\r', '\n']),
        "a b|c\\d|\"q\"",
        "argv fidelity broken"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("altshim[fwdtest] → recursion-test.exe"),
        "verbose line missing: {stderr}"
    );
    assert!(
        stderr.contains("a b c\\d \"q\""),
        "verbose must show the exact final args: {stderr}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
