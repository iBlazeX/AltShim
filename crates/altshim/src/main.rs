use altshim::apply::apply;
use altshim::config::{load_tables, read_pins};
use altshim::detect::{probe, shim_dir_on_path, wsl_available, wsl_probe};
use altshim::plan::build_plan;
use std::path::PathBuf;

mod shim;
mod guided;
mod menu;

pub(crate) const JS_NAMES: &[&str] = &["npm", "pnpm", "yarn", "npx"];
pub(crate) const PY_NAMES: &[&str] = &["pip", "virtualenv", "venv"];
pub(crate) const WSL_NAMES: &[&str] = &[
    "gcc", "g++", "cc", "make", "cmake", "ninja", "python3", "pip3", "node",
    "git", "curl", "wget", "clang", "rustc", "cargo", "go", "java", "javac",
    "dotnet", "ld", "ar", "pkg-config", "gzip", "tar",
];

// Probe list = shim names + every pair-table target (the alternatives we
// route TO — bun, uv, …). Without the targets, an installed alternative can
// never be a routing candidate (v0.2.3).
pub(crate) fn collect_probe_names(
    shim_names: &[&str],
    extra: &[&str],
    tables: &std::collections::BTreeMap<(String, String), altshim_common::Mapping>,
) -> Vec<String> {
    let mut names: Vec<String> = shim_names
        .iter()
        .chain(extra.iter())
        .map(|s| s.to_string())
        .collect();
    names.extend(tables.keys().map(|(_, t)| t.clone()));
    names.sort();
    names.dedup();
    names
}

// v0.4: single-folder layout -- the install dir IS the shim dir. Default:
// the directory containing the running exe (ALTSHIM_HOME overrides, tests).
pub(crate) fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("ALTSHIM_HOME") {
        return PathBuf::from(h);
    }
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

fn usage() -> ! {
    eprintln!("usage: altshim scan [--apply] [--force] [--to <tool>] [--domain wsl]\n       altshim status\n       altshim remove <name>\n       altshim enable|disable <domain>");
    std::process::exit(2);
}

// Single binary (v0.2): role from our own filename — "altshim" (any case,
// with or without .exe) runs the CLI; any other name runs shim mode.
pub enum Role {
    Cli,
    Shim,
}

pub fn role() -> Role {
    let exe = std::env::current_exe()
        .map(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        })
        .unwrap_or_default();
    let base = exe.to_lowercase();
    let base = base.strip_suffix(".exe").unwrap_or(&base);
    if base == "altshim" {
        Role::Cli
    } else {
        Role::Shim
    }
}

fn main() {
    match role() {
        Role::Cli => cli_main(),
        Role::Shim => shim::main_flow(),
    }
}

fn cli_main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--version") {
        println!("altshim {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    match args.first().map(String::as_str) {
        // v0.3: bare `altshim` opens the interactive manager.
        None | Some("menu") => menu::run_menu(),
        Some("map") => menu::run_map(),
        Some("scan") => scan(&args[1..]),
        Some("status") => print!("{}", altshim::status::status()),
        Some("remove") => match args.get(1) {
            Some(n) => match altshim::status::remove(n) {
                Ok(()) => println!("removed {n}"),
                Err(e) => {
                    eprintln!("altshim: remove failed: {e}");
                    std::process::exit(1);
                }
            },
            None => usage(),
        },
        Some("enable") | Some("disable") => {
            let enabled = args[0] == "enable";
            match args.get(1) {
                Some(d) => match altshim::status::set_domain_enabled(d, enabled) {
                    Ok(n) => println!(
                        "{n} shim(s) in domain {d} {}",
                        if enabled { "enabled" } else { "disabled" }
                    ),
                    Err(e) => {
                        eprintln!("altshim: failed: {e}");
                        std::process::exit(1);
                    }
                },
                None => usage(),
            }
        }
        _ => {
            println!("tip: run `altshim` with no arguments for the interactive manager");
            usage()
        }
    }
}

fn scan(args: &[String]) {
    let mut do_apply = false;
    let mut force = false;
    let mut to_flag: Option<String> = None;
    let mut wsl_domain = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--apply" => do_apply = true,
            "--force" => force = true,
            "--to" => {
                i += 1;
                match args.get(i) {
                    Some(v) => to_flag = Some(v.clone()),
                    None => {
                        eprintln!("altshim: --to requires a value");
                        std::process::exit(2);
                    }
                }
            }
            "--domain" => {
                i += 1;
                match args.get(i).map(String::as_str) {
                    Some("wsl") => wsl_domain = true,
                    Some(other) => {
                        eprintln!("altshim: unknown --domain value: {other} (expected wsl)");
                        std::process::exit(2);
                    }
                    None => {
                        eprintln!("altshim: --domain requires a value");
                        std::process::exit(2);
                    }
                }
            }
            other => {
                eprintln!("unknown scan flag: {other}");
                usage();
            }
        }
        i += 1;
    }

    // v0.2.3 fix: probe the pair-table TARGETS too (bun, uv, …). Until now
    // only the shim names were probed, so an installed alternative could
    // never be a routing candidate — routing could not succeed end-to-end.
    let tables = load_tables();
    let names = collect_probe_names(JS_NAMES, PY_NAMES, &tables);
    let probes = probe(&names);
    // v0.2.1 defect 3: availability is probed ALWAYS (it used to be probed
    // only when the opt-in wsl domain was enabled, so a default scan printed
    // "wsl available: false" on machines that have WSL).
    let wsl_available = wsl_available();
    let mut wsl_tools: Vec<String> = Vec::new();
    if wsl_domain && wsl_available {
        if let Some(w) = wsl_probe(WSL_NAMES) {
            wsl_tools = w.iter().map(|t| t.name.clone()).collect();
        }
    }

    let shim_dir_on_path = shim_dir_on_path();
    let mut shim_names: Vec<&str> = JS_NAMES.to_vec();
    shim_names.extend_from_slice(PY_NAMES);
    if wsl_domain {
        shim_names.extend_from_slice(WSL_NAMES);
    }
    let pins = read_pins();
    let plan = match build_plan(
        &probes,
        &shim_names,
        &tables,
        &pins.route,
        to_flag.as_deref(),
        !shim_dir_on_path,
        wsl_available,
        force,
        &wsl_tools,
    ) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("altshim: {e}");
            std::process::exit(2);
        }
    };
    // strict = true (user config) disables the stub's fallthrough per entry.
    let mut plan = plan;
    if pins.strict {
        for c in plan.create.iter_mut() {
            c.entry.strict = Some(true);
        }
    }

    println!(
        "altshim scan ({}):",
        if do_apply { "apply" } else { "dry run — use --apply to write" }
    );

    // State of the world first (v0.2.2 UX), then per-name dispositions.
    println!("  found:");
    let mut any_installed = false;
    for p in &probes {
        if let Some(at) = &p.path {
            any_installed = true;
            match &p.version {
                Some(v) => println!("    {:<12} {}  {}", p.name, v, at.display()),
                None => println!("    {:<12} {}", p.name, at.display()),
            }
        }
    }
    if !any_installed {
        println!("    (none of the supported tools are installed)");
    }
    if plan.wsl_available {
        if wsl_domain && !wsl_tools.is_empty() {
            println!("    {:<12} linux tools: {}", "wsl", wsl_tools.join(", "));
        } else if wsl_domain {
            println!("    {:<12} available, no matching linux tools found", "wsl");
        } else {
            println!(
                "    {:<12} available (domain not enabled — re-run with --domain wsl)",
                "wsl"
            );
        }
    }

    // v0.3: scan is an inventory -- dispositions live in the guided `map`
    // flow (menu option 1 / `altshim map`).
    if do_apply {
        match apply(&plan, force) {
            Ok(r) => {
                println!("  applied {} shim(s)", r.created.len());
                for name in &r.removed {
                    println!("  removed: {name} (target gone)");
                }
                for name in &r.left_disabled {
                    println!("  left disabled: {name} (altshim enable <domain> restores it)");
                }
                if let Some(msg) = r.path_message {
                    println!("{msg}");
                }
            }
            Err(e) => {
                eprintln!("altshim: apply failed: {e}");
                std::process::exit(1);
            }
        }
    }
}

pub(crate) fn kind_name(e: &altshim_common::ShimEntry) -> &'static str {
    match e.kind {
        altshim_common::Kind::Forward => "forward",
        altshim_common::Kind::Mapped => "mapped",
        altshim_common::Kind::Wsl => "wsl",
    }
}

#[cfg(test)]
mod probe_names_tests {
    use super::*;
    use std::collections::BTreeMap;

    fn test_mapping(from: &str, to: &str) -> altshim_common::Mapping {
        altshim_common::Mapping::parse(&format!(
            "[from]\nname = \"{from}\"\n[to]\ncommand = \"{to}\"\n\n[verbs]\ninstall = \"install\"\n"
        ))
        .unwrap()
    }

    // v0.2.3: the probe list must include the pair-table targets (bun, uv,
    // …) — routing candidates come from the probe set, so a missing target
    // probe made end-to-end routing impossible.
    #[test]
    fn probe_list_includes_pair_table_targets() {
        let mut tables = BTreeMap::new();
        tables.insert(
            ("npm".to_string(), "bun".to_string()),
            test_mapping("npm", "bun"),
        );
        tables.insert(
            ("pip".to_string(), "uv".to_string()),
            test_mapping("pip", "uv"),
        );
        let names = collect_probe_names(JS_NAMES, PY_NAMES, &tables);
        for expected in ["bun", "uv", "npm", "pip", "virtualenv"] {
            assert!(
                names.iter().any(|n| n == expected),
                "missing {expected} in {names:?}"
            );
        }
        // deduped: a table target that is also a shim name appears once
        assert_eq!(names.iter().filter(|n| *n == "npm").count(), 1);
        assert_eq!(names.iter().filter(|n| *n == "pip").count(), 1);
    }
}
