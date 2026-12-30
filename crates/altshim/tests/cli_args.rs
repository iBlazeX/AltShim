//! Task 3 minor #3: CLI arg hygiene — unknown --domain values and a trailing
//! --to must be loud errors, not silence. Runs the real binary (sibling on
//! CI/Linux, ALTSHIM_TEST_BINS on cross-build hosts), so it proves dispatch on
//! every host the suite runs on.

#![allow(dead_code)]

mod common;

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    let dir = std::env::temp_dir().join(format!("altshim-cliargs-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Command::new(common::built_exe())
        .args(args)
        .env("ALTSHIM_HOME", &dir)
        .env("ALTSHIM_USER_HOME", &dir)
        .output()
        .unwrap()
}

#[test]
fn unknown_domain_value_is_an_error() {
    let out = run(&["scan", "--domain", "banana"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("unknown --domain"), "stderr: {err}");
    assert!(err.contains("banana"), "stderr: {err}");
}

#[test]
fn trailing_to_without_value_is_an_error() {
    let out = run(&["scan", "--to"]);
    assert_eq!(
        out.status.code(),
        Some(2),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("--to requires a value"), "stderr: {err}");
}
