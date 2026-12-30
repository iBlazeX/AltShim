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
pub fn probe(names: &[&str]) -> Vec<ToolProbe> {
    names
        .iter()
        .map(|n| {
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
