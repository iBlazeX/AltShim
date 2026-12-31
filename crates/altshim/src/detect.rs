use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct ToolProbe {
    pub name: String,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

// The shim home (ALTSHIM_HOME or %LOCALAPPDATA%\altshim): its shims dir holds
// our own copies, which must never count as installed tools (re-scan) and
// must never mask a real install earlier on PATH.
fn shim_dir() -> Option<PathBuf> {
    let base = std::env::var_os("ALTSHIM_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("LOCALAPPDATA").map(|l| PathBuf::from(l).join("altshim"))
        })?;
    Some(base.join("shims"))
}

// Case-insensitive directory equality with a canonicalize-first pass; when
// canonicalize fails (disconnected drives) the raw compare stays
// case-insensitive — minors #4/#6.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
    }
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let skip = shim_dir();
    for dir in std::env::split_paths(&path) {
        if skip.as_ref().map(|s| same_dir(s, &dir)).unwrap_or(false) {
            continue;
        }
        for cand in [format!("{name}.exe"), name.to_string()] {
            let p = dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

// PATH lookup + `--version` for each name.
pub fn probe<S: AsRef<str>>(names: &[S]) -> Vec<ToolProbe> {
    names
        .iter()
        .map(|n| {
            let n = n.as_ref();
            let path = find_on_path(n);
            let version = path.as_ref().and_then(|p| {
                Command::new(p)
                    .arg("--version")
                    .output()
                    .ok()
                    .filter(|o| o.status.success())
                    .map(|o| {
                        String::from_utf8_lossy(&o.stdout)
                            .lines()
                            .next()
                            .unwrap_or("")
                            .trim()
                            .to_string()
                    })
                    .filter(|s| !s.is_empty())
            });
            ToolProbe {
                name: (*n).to_string(),
                path,
                version,
            }
        })
        .collect()
}

// Cheap availability check (v0.2.1 defect 3): wsl.exe locatable AND
// `wsl -l -q` lists an actual distro. `wsl --status` alone lies on bare CI
// runners, and the list output is UTF-16LE — hence the manual decode.
// Returns false on non-Windows hosts (a dev-host wsl.exe on PATH is not ours).
pub fn wsl_available() -> bool {
    if !cfg!(windows) {
        return false;
    }
    let Some(wsl) = locate_wsl() else {
        return false;
    };
    let out = match Command::new(&wsl).args(["--list", "--quiet"]).output() {
        Ok(o) if o.status.success() => o,
        _ => return false,
    };
    utf16_lossy_lines(&out.stdout).iter().any(|l| !l.trim().is_empty())
}

fn utf16_lossy_lines(bytes: &[u8]) -> Vec<String> {
    let units: Vec<u16> = bytes
        .chunks(2)
        .map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)]))
        .collect();
    String::from_utf16_lossy(&units)
        .lines()
        .filter(|l| l.chars().any(|c| c.is_alphanumeric())) // drop NUL/whitespace junk
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

// Probe the default WSL distro for tools. None when WSL is absent.
pub fn wsl_probe(tools: &[&str]) -> Option<Vec<ToolProbe>> {
    let wsl = locate_wsl()?;
    let script = tools
        .iter()
        .map(|t| format!("command -v {t}"))
        .collect::<Vec<_>>()
        .join("; ");
    let out = Command::new(&wsl)
        .args(["--exec", "sh", "-c", &format!("{script}; exit 0")])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let found: Vec<String> = stdout.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_string).collect();
    Some(
        tools
            .iter()
            .filter(|t| found.iter().any(|f| f.as_str() == **t || f.ends_with(&format!("/{t}"))))
            .map(|t| ToolProbe {
                name: (*t).to_string(),
                path: None,
                version: None,
            })
            .collect(),
    )
}

fn locate_wsl() -> Option<PathBuf> {
    if cfg!(windows) {
        let system = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Windows"));
        let sys32 = system.join("System32").join("wsl.exe");
        if sys32.exists() {
            return Some(sys32);
        }
        let sysnative = system.join("Sysnative").join("wsl.exe");
        sysnative.exists().then_some(sysnative)
    } else {
        // Non-Windows dev host: only succeed if a wsl.exe is literally on PATH.
        find_on_path("wsl")
    }
}

#[cfg(test)]
mod same_dir_tests {
    use super::*;
    use std::path::Path;

    // v0.2.1 defect 3: wsl -l -q output is UTF-16LE with CRLF; the decode
    // must yield non-empty lines for a real distro and none for bare output.
    #[test]
    fn utf16_decode_extracts_distro_lines() {
        let debian: Vec<u8> = "Debian\r\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(utf16_lossy_lines(&debian), vec!["Debian".to_string()]);
        // UTF-16LE NUL-byte pairs (empty list) decode to nothing usable.
        assert!(utf16_lossy_lines(&[0x00, 0x00, 0x0a, 0x00]).is_empty());
        // Odd trailing byte (split write) must not panic — value is
        // best-effort (padded low byte).
        let _ = utf16_lossy_lines(&[0x44, 0x00, 0x65]);
    }

    // Case-insensitive equality with a canonicalize-first pass; when
    // canonicalize fails (disconnected drives) the raw compare must still be
    // case-insensitive — minors #4/#6.
    #[test]
    fn same_dir_matches_case_insensitively_without_canonicalize() {
        let a = Path::new("/definitely-not-a-real-dir/Shims");
        let b = Path::new("/definitely-not-a-real-dir/SHIMS");
        assert!(same_dir(a, b));
        assert!(same_dir(Path::new("/x"), Path::new("/x")));
    }

    #[test]
    fn same_dir_distinguishes_real_different_dirs() {
        let a = std::env::temp_dir().join(format!("sd-a-{}", std::process::id()));
        let b = std::env::temp_dir().join(format!("sd-b-{}", std::process::id()));
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();
        assert!(!same_dir(&a, &b));
        // Same dir via a differently-cased-but-equivalent spelling on a real
        // path: canonicalize normalizes it where the FS is case-insensitive;
        // on Linux the raw fallback still says equal.
        let a_up_buf = a.to_string_lossy().to_uppercase();
        let a_up = Path::new(&a_up_buf);
        assert!(same_dir(&a, a_up));
        std::fs::remove_dir_all(&a).unwrap();
        std::fs::remove_dir_all(&b).unwrap();
    }
}

// True when the shim directory is on this process' PATH.
pub fn shim_dir_on_path() -> bool {
    let shims = crate_shim_dir();
    std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .any(|p| same_dir(&p, &shims))
}

fn crate_shim_dir() -> std::path::PathBuf {
    if let Some(h) = std::env::var_os("ALTSHIM_HOME") {
        return std::path::PathBuf::from(h);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("altshim").join("shims")
}
