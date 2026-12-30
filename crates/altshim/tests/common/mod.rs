// Windows Defender briefly locks freshly-linked exes (os error 32, sharing
// violation); retry copies instead of failing the suite.
use std::process::Command;

#[allow(dead_code)]
pub fn copy_retry(src: &std::path::Path, dst: &std::path::Path) {
    // Destination dirs may not exist yet depending on test execution order
    // (os error 3 on master CI: mapped suite ran before the fixture that
    // created `shims/`).
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).expect("create copy destination dir");
    }
    for i in 0..20 {
        match std::fs::copy(src, dst) {
            Ok(_) => return,
            Err(e) if e.raw_os_error() == Some(32) && i < 19 => {
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            Err(e) => panic!("copy {src:?} -> {dst:?}: {e}"),
        }
    }
}

/// Path of the built altshim.exe: ALTSHIM_TEST_BINS dir, or the test exe's
/// own directory (CI/local builds keep them side by side).
#[allow(dead_code)]
pub fn built_exe() -> std::path::PathBuf {
    if let Some(b) = std::env::var_os("ALTSHIM_TEST_BINS") {
        return std::path::PathBuf::from(b).join("altshim.exe");
    }
    // CI/local builds keep bins and test exes side by side...
    let sibling = std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("altshim.exe");
    if sibling.exists() {
        return sibling;
    }
    // ...plain same-host runs can use the compile-time path.
    std::path::PathBuf::from(env!("CARGO_BIN_EXE_altshim"))
}

/// True only when wsl.exe exists AND a distro is installed (CI runners ship a
/// bare wsl.exe whose --status succeeds but which cannot exec anything).
#[allow(dead_code)]
pub fn wsl_distro_available() -> bool {
    let status = Command::new("C:\\Windows\\System32\\wsl.exe").arg("--status").output();
    if !matches!(status, Ok(ref o) if o.status.success()) {
        return false;
    }
    let distros = Command::new("C:\\Windows\\System32\\wsl.exe")
        .arg("--list")
        .arg("--quiet")
        .output();
    matches!(distros, Ok(ref o) if {
        let units: Vec<u16> = o
            .stdout
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]))
            .collect();
        String::from_utf16_lossy(&units).chars().any(|c| c.is_alphabetic())
    })
}
