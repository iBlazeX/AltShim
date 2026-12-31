//! Interactive manager (v0.3): `altshim` with no arguments opens this menu —
//! the same experience the PS1 bootstrap used to provide, living in the exe.

use altshim::apply::apply;
use crate::guided;
use crate::{collect_probe_names, home_dir, kind_name, JS_NAMES, PY_NAMES, WSL_NAMES};

use altshim::config::load_tables;
use altshim::detect::{probe, wsl_available, wsl_probe};
use altshim::plan::build_plan;
use colored::Colorize;
use std::io::{self, IsTerminal, Write};

fn is_interactive() -> bool {
    io::stdin().is_terminal()
}

fn clear_screen() {
    let _ = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/c", "cls"]).spawn()
    } else {
        std::process::Command::new("clear").spawn()
    }
    .map(|mut c| c.wait());
}

fn pause() {
    print!("\nPress Enter to continue...");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    clear_screen();
}

fn add_to_path() {
    #[cfg(windows)]
    {
        let shims = home_dir();
        // Registry-backed User PATH via one PowerShell call — this menu
        // action is the explicit, user-initiated consent (spec sec. 6).
        let script = format!(
            "$p=[Environment]::GetEnvironmentVariable('Path','User'); \
             if (($p -split ';') -notcontains '{}') {{ \
             [Environment]::SetEnvironmentVariable('Path', \"$p;{}\", 'User'); 'added' }} else {{ 'already' }}",
            shims.display(),
            shims.display()
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output();
        match out {
            Ok(o) if o.status.success() => {
                let s = String::from_utf8_lossy(&o.stdout);
                if s.contains("added") {
                    println!("{}", format!("{} added to User PATH", shims.display()).green());
                } else {
                    println!("{} already on User PATH", shims.display());
                }
            }
            _ => println!(
                "{}",
                format!(
                    "could not update User PATH automatically -- add {} manually",
                    shims.display()
                )
                .yellow()
            ),
        }
    }
    #[cfg(not(windows))]
    {
        println!("PATH management is Windows-only");
    }
}

fn do_map() {
    let tables = load_tables();
    let names = collect_probe_names(JS_NAMES, PY_NAMES, &tables);
    let probes = probe(&names);
    let wsl_ok = wsl_available();
    let wsl_found: Vec<String> = if wsl_ok {
        wsl_probe(WSL_NAMES).unwrap_or_default().iter().map(|t| t.name.clone()).collect()
    } else {
        Vec::new()
    };
    let current: std::collections::BTreeMap<String, String> =
        altshim_common::ShimConfig::load(&home_dir().join("shims.toml"))
            .unwrap_or_default()
            .shims
            .iter()
            .map(|(k, v)| (k.clone(), v.target.clone()))
            .collect();
    let choices = guided::collect_choices(
        &|q| {
            println!("{}", q.cyan());
            print!("your choice: ");
            let _ = io::stdout().flush();
            let mut line = String::new();
            let _ = io::stdin().read_line(&mut line);
            line
        },
        &probes,
        &tables,
        wsl_ok,
        &wsl_found,
        &current,
    );
    let routes = guided::valid_routes(&choices, &tables);
    if routes.is_empty() && !choices.wsl_domain {
        println!("{}", "nothing selected -- nothing to apply.".yellow());
        return;
    }

    let wsl_tools = choices.wsl_tools.clone();
    let mut shim_names: Vec<&str> = JS_NAMES.to_vec();
    shim_names.extend_from_slice(PY_NAMES);
    if choices.wsl_domain {
        // only the tools the user chose
        shim_names.extend(wsl_tools.iter().map(|t| t.as_str()));
    }

    let plan = match build_plan(
        &probes,
        &shim_names,
        &tables,
        &routes, // guided choices act as pins: they win over auto-routing
        None,
        !altshim::detect::shim_dir_on_path(),
        choices.wsl_domain,
        false,
        &wsl_tools,
    ) {
        Ok(p) => p,
        Err(e) => {
            println!("{}: {e}", "map failed".red());
            return;
        }
    };

    for c in &plan.create {
        println!(
            "  {} {} {} {} ({})",
            "map".green(),
            c.name,
            "->".dimmed(),
            c.entry.target.green(),
            kind_name(&c.entry)
        );
    }
    match apply(&plan, false) {
        Ok(r) => {
            let mut msg = format!("applied {} shim(s)", r.created.len());
            if r.created.is_empty() {
                msg.push_str(" (already up to date or nothing selected)");
            }
            println!("{}", msg.green());
            for name in &r.removed {
                println!("  removed: {name} (target gone)");
            }
            if let Some(m) = r.path_message {
                println!("{}", m.yellow());
            }
        }
        Err(e) => println!("{}: apply failed: {e}", "error".red()),
    }
}

fn do_uninstall() {
    println!(
        "{}",
        "This removes ALL altshim shims and its config (the exe stays).".yellow()
    );
    print!("Type 'yes' to confirm: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let _ = io::stdin().read_line(&mut line);
    if line.trim() == "yes" {
        let shims = home_dir();
        if shims.exists() {
            let _ = std::fs::remove_dir_all(&shims);
        }
        let cfg = home_dir();
        if cfg.exists() {
            let _ = std::fs::remove_dir_all(&cfg);
        }
        println!("{}", "shims + config removed.".green());
    } else {
        println!("cancelled.");
    }
}

pub fn run_map() {
    if !is_interactive() {
        println!("altshim map is interactive -- use `altshim scan --apply` for automation");
        std::process::exit(2);
    }
    do_map();
}

// Latest release tag from GitHub (best-effort; None = unknown/no network).
fn latest_release_tag() -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    let out = std::process::Command::new("curl.exe")
        .args([
            "-s", "--max-time", "10",
            "https://api.github.com/repos/iBlazeX/AltShim/releases/latest",
        ])
        .output()
        .ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    let key = "\"tag_name\"";
    let i = s.find(key)?;
    let rest = &s[i + key.len()..];
    let a = rest.find('"')? + 1;
    let b = rest[a..].find('"')? + a;
    Some(rest[a..b].to_string())
}

fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |v: &str| {
        v.trim_start_matches('v')
            .split('.')
            .map(|x| x.parse::<u64>().unwrap_or(0))
            .collect::<Vec<u64>>()
    };
    let (l, c) = (parse(latest), parse(current));
    for i in 0..3 {
        let lv = l.get(i).copied().unwrap_or(0);
        let cv = c.get(i).copied().unwrap_or(0);
        if lv != cv {
            return lv > cv;
        }
    }
    false
}

fn do_update(tag: &str) {
    let arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x64" };
    let url = format!(
        "https://github.com/iBlazeX/AltShim/releases/download/{tag}/altshim-{arch}.exe"
    );
    let exe = home_dir().join("altshim.exe");
    let new = home_dir().join("altshim-new.exe");
    println!("downloading {tag} ...");
    let dl = std::process::Command::new("curl.exe")
        .args(["-sSL", "--retry", "3", "-o"])
        .arg(&new)
        .arg(&url)
        .output();
    match dl {
        Ok(o) if o.status.success() && new.metadata().map(|m| m.len() > 100_000).unwrap_or(false) => {}
        _ => {
            println!("{}: download failed -- get it from {}", "error".red(), url);
            return;
        }
    }
    // A running exe can be RENAMED on Windows, just not overwritten.
    let old = home_dir().join("altshim-old.exe");
    let _ = std::fs::remove_file(&old);
    match std::fs::rename(&exe, &old) {
        Ok(_) => {}
        Err(e) => {
            println!("{}: could not swap the exe ({e})", "error".red());
            let _ = std::fs::remove_file(&new);
            return;
        }
    }
    match std::fs::rename(&new, &exe) {
        Ok(_) => println!(
            "{} updated to {}. exit and relaunch `altshim` to use it.",
            "done".green(),
            tag.green()
        ),
        Err(e) => println!("{}: swap failed ({e}) -- new exe at {}", "error".red(), new.display()),
    }
}

pub fn run_menu() {
    if !is_interactive() {
        crate::usage();
    }
    clear_screen();
    // update check: shown in the header only when a NEWER release exists
    let update = latest_release_tag()
        .filter(|t| is_newer(t, env!("CARGO_PKG_VERSION")));
    loop {
        let version = env!("CARGO_PKG_VERSION");
        println!("{}", format!("  AltShim v{version}").cyan());
        if let Some(tag) = &update {
            println!(
                "{}",
                format!("  update available: {tag} -- re-run the install one-liner to get it").yellow()
            );
        }
        println!(
            "  {}",
            format!("shims: {}", home_dir().display()).dimmed()
        );
        println!();
        println!("  [{}] Map commands (guided setup)", "1".cyan());
        println!("  [{}] Status", "2".cyan());
        println!("  [{}] Add shim dir to User PATH", "3".cyan());
        println!("  [{}] Uninstall shims + config", "4".cyan());
        if let Some(tag) = &update {
            println!("  [{}] {}", "u".yellow(), format!("Update to {tag}").yellow());
        }
        println!("  [{}] Exit", "x".cyan());
        print!("{}", "\n  choice [1]: ".dimmed());
        let _ = io::stdout().flush();
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        let choice = line.trim();
        match choice {
            "" | "1" => {
                do_map();
                pause();
            }
            "2" => {
                print!("{}", altshim::status::status());
                pause();
            }
            "3" => {
                add_to_path();
                pause();
            }
            "4" => {
                do_uninstall();
                pause();
            }
            "u" | "U" if update.is_some() => {
                if let Some(tag) = &update {
                    do_update(tag);
                }
                pause();
            }
            "x" | "X" | "q" => return,
            other => {
                println!("{} unknown option: {other}", "error".red());
                pause();
            }
        }
    }
}
