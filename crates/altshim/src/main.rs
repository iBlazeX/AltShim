use altshim::apply::apply;
use altshim::detect::{probe, wsl_probe};
use altshim::plan::build_plan;
use altshim_common::{load_mappings, ShimConfig};
use std::collections::BTreeMap;
use std::path::PathBuf;

mod embedded_tables;

const JS_NAMES: &[&str] = &["npm", "pnpm", "yarn", "npx"];
const PY_NAMES: &[&str] = &["pip", "virtualenv", "venv"];

fn home_dir() -> PathBuf {
    if let Some(h) = std::env::var_os("ALTSHIM_HOME") {
        return PathBuf::from(h);
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("altshim")
}

fn tables() -> BTreeMap<(String, String), altshim_common::Mapping> {
    let mut t = embedded_tables::shipped();
    // user overrides (user file fully replaces the shipped pair)
    let overrides = home_dir().join("overrides");
    if let Ok(o) = load_mappings(PathBuf::from("/nonexistent").as_path(), &overrides) {
        for (k, v) in o {
            t.insert(k, v);
        }
    }
    t
}

fn usage() -> ! {
    eprintln!("usage: altshim scan [--apply] [--force] [--to <tool>] [--domain wsl]\n       altshim status\n       altshim remove <name>\n       altshim enable|disable <domain>");
    std::process::exit(2);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("scan") => scan(&args[1..]),
        _ => usage(),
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
                to_flag = Some(args.get(i).cloned()).flatten();
            }
            "--domain" => {
                i += 1;
                if args.get(i).map(String::as_str) == Some("wsl") {
                    wsl_domain = true;
                }
            }
            other => {
                eprintln!("unknown scan flag: {other}");
                usage();
            }
        }
        i += 1;
    }

    let mut names: Vec<&str> = JS_NAMES.to_vec();
    names.extend_from_slice(PY_NAMES);
    let mut probes = probe(&names);
    let mut wsl_available = false;
    if wsl_domain {
        if let Some(w) = wsl_probe(&["gcc", "make", "python3"]) {
            wsl_available = true;
            for t in w {
                probes.push(altshim::detect::ToolProbe {
                    name: t.name,
                    path: None,
                    version: None,
                });
            }
        }
    }

    let shim_dir_on_path = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .any(|p| p == home_dir().join("shims"));
    let mut shim_names: Vec<&str> = JS_NAMES.to_vec();
    shim_names.extend_from_slice(PY_NAMES);
    if wsl_domain {
        shim_names.push("gcc");
        shim_names.push("make");
        shim_names.push("python3");
    }
    let plan = match build_plan(
        &probes,
        &shim_names,
        &tables(),
        &read_pins(),
        to_flag.as_deref(),
        !shim_dir_on_path,
        wsl_available,
        force,
    ) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("altshim: {e}");
            std::process::exit(2);
        }
    };

    println!("altshim scan ({}):", if do_apply { "apply" } else { "dry run — use --apply to write" });
    for c in &plan.create {
        println!("  create {} → {} ({})", c.name, c.entry.target, kind_name(&c.entry));
    }
    for x in &plan.conflicts {
        println!(
            "  conflict — {} is installed at {}; not shimming (use `altshim scan --force`)",
            x.name,
            x.at.display()
        );
    }
    for s in &plan.skipped {
        println!("  skip {}: {}", s.name, s.why);
    }
    println!("  wsl available: {}", plan.wsl_available);

    if do_apply {
        match apply(&plan, force) {
            Ok(r) => {
                println!("  applied {} shim(s)", r.created.len());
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

fn kind_name(e: &altshim_common::ShimEntry) -> &'static str {
    match e.kind {
        altshim_common::Kind::Forward => "forward",
        altshim_common::Kind::Mapped => "mapped",
        altshim_common::Kind::Wsl => "wsl",
    }
}

fn read_pins() -> BTreeMap<String, String> {
    let cfg = home_dir().join("config.toml");
    let text = std::fs::read_to_string(cfg).unwrap_or_default();
    #[derive(serde::Deserialize)]
    struct PinFile {
        #[serde(default)]
        route: BTreeMap<String, String>,
    }
    toml::from_str::<PinFile>(&text).map(|p| p.route).unwrap_or_default()
}
