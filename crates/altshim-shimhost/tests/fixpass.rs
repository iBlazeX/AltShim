// Final-review fix pass: stub-level tests (positional passthrough, flag
// passthrough, PATH fallthrough, override-hint layout).

#![cfg(windows)]

use std::path::PathBuf;
use std::process::Command;

fn test_bins() -> PathBuf {
    PathBuf::from(
        std::env::var("ALTSHIM_TEST_BINS")
            .expect("ALTSHIM_TEST_BINS must point at altshim-shimhost.exe + argv-echo.exe"),
    )
}

fn venv_table() -> &'static str {
    "[from]\nname = \"virtualenv\"\n[to]\ncommand = \"uv\"\nprefix = \"venv\"\n\
     [verbs]\n--python = \"--python\"\n-p = \"--python\"\n\
     [no-equivalent]\nverbs = [\"-c\", \"--copies\"]\n[divergence-notices]\nnotes = []\n"
}

fn npm_table() -> &'static str {
    "[from]\nname = \"npm\"\n[to]\ncommand = \"bun\"\n\
     [verbs]\ninstall = \"install\"\n[no-equivalent]\nverbs = [\"config\"]\n[divergence-notices]\nnotes = []\n"
}

struct Shim {
    exe: PathBuf,
    cfg: PathBuf,
    shims: PathBuf,
    other: PathBuf,
}

impl Shim {
    fn new(name: &str, table: &str, domain: &str, strict: bool) -> Shim {
        let tmp = std::env::temp_dir().join(format!(
            "altshim-fix-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let shims = tmp.join("shims");
        let other = tmp.join("other");
        std::fs::create_dir_all(&shims).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        // Defender briefly locks freshly-built exes on CI runners; retry.
        let copy_retry = |src: &PathBuf, dst: PathBuf| {
            for i in 0..10 {
                match std::fs::copy(src, &dst) {
                    Ok(_) => break,
                    Err(e) if e.raw_os_error() == Some(32) && i < 9 => {
                        std::thread::sleep(std::time::Duration::from_millis(200));
                    }
                    Err(e) => panic!("copy {src:?}: {e}"),
                }
            }
        };
        copy_retry(
            &test_bins().join("altshim-shimhost.exe"),
            shims.join(format!("{name}.exe")),
        );
        // a same-named binary OUTSIDE the shim dir: the fallthrough target
        copy_retry(
            &test_bins().join("argv-echo.exe"),
            other.join(format!("{name}.exe")),
        );
        // the mapped tables target argv-echo.exe itself — it must resolve on PATH
        copy_retry(
            &test_bins().join("argv-echo.exe"),
            other.join("argv-echo.exe"),
        );
        let strict_line = if strict { "strict = true\n" } else { "" };
        let cfg = tmp.join("shims.toml");
        std::fs::write(
            &cfg,
            format!(
                "[shims.{name}]\nkind = \"mapped\"\ntarget = \"argv-echo.exe\"\ndomain = \"{domain}\"\n{strict_line}table = '''\n{table}'''\n"
            ),
        )
        .unwrap();
        Shim { exe: shims.join(format!("{name}.exe")), cfg, shims, other }
    }

    fn path(&self) -> String {
        format!("{};{}", self.shims.display(), self.other.display())
    }

    fn run(&self, args: &[&str]) -> std::process::Output {
        Command::new(&self.exe)
            .args(args)
            .env("ALTSHIM_CONFIG", &self.cfg)
            .env("PATH", self.path())
            .output()
            .unwrap()
    }
}

impl Drop for Shim {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.cfg.parent().unwrap());
    }
}

// Fix C4: positional-first CLIs (virtualenv/venv) pass argv through with the
// prefix inserted — `virtualenv .venv` must work.
#[test]
fn positional_first_invocation_passes_through() {
    let shim = Shim::new("virtualenv", venv_table(), "python", false);
    let out = shim.run(&[".venv"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "venv|.venv");
}

// Fix C4 guard: a positional run must never blindly carry no_equivalent flags
// (`virtualenv .venv -c` would flip meaning: -c = --clear in uv venv).
#[test]
fn positional_run_still_fails_on_no_equivalent_flags() {
    let shim = Shim::new("virtualenv", venv_table(), "python", false);
    let out = shim.run(&[".venv", "-c"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no uv equivalent"), "{err}");
}

// Fix I4: leading flags that no table maps pass through verbatim — the target
// CLI hard-errors on truly unknown ones (bun's own failure mode).
#[test]
fn leading_flags_pass_through() {
    let shim = Shim::new("npm", npm_table(), "js", false);
    let out = shim.run(&["-v"]);
    assert_eq!(out.status.code(), Some(7), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "-v");
}

// Fix I1: unmapped verb falls through to the next PATH entry with the same
// name (spec §6) — the fallthrough target receives the ORIGINAL argv.
#[test]
fn unmapped_verb_falls_through_to_next_path_entry() {
    let shim = Shim::new("npm", npm_table(), "js", false);
    let out = shim.run(&["frobnicate", "x"]);
    assert_eq!(
        out.status.code(),
        Some(7),
        "fallthrough target must run: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim_end_matches(['\r', '\n']), "frobnicate|x");
}

// Fix I1: strict = true on the entry keeps the loud failure (no fallthrough).
#[test]
fn strict_entry_fails_loud_instead_of_falling_through() {
    let shim = Shim::new("npm", npm_table(), "js", true);
    let out = shim.run(&["frobnicate", "x"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no bun equivalent"), "{err}");
}

// Fix I1 dead end: no same-named entry later on PATH → still loud.
#[test]
fn fallthrough_dead_end_is_loud() {
    let shim = Shim::new("npm", npm_table(), "js", false);
    // PATH without the `other` dir: no same-named binary anywhere.
    let out = Command::new(&shim.exe)
        .args(["frobnicate", "x"])
        .env("ALTSHIM_CONFIG", &shim.cfg)
        .env("PATH", shim.shims.display().to_string())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no bun equivalent"), "{err}");
}

// Fix I5b: the override hint names the pair layout.
#[test]
fn override_hint_names_pair_layout() {
    let shim = Shim::new("npm", npm_table(), "js", true);
    let out = shim.run(&["config", "get"]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("overrides/npm/bun.toml"),
        "hint must name ~/.altshim/overrides/<from>/<target>.toml: {err}"
    );
}
