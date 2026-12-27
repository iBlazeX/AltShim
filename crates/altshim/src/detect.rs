use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone)]
pub struct ToolProbe {
    pub name: String,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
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
