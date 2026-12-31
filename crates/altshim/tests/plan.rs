//! Task 9: probe / choose_routes / build_plan against fixture PATH dirs.

use altshim::detect::{probe, wsl_probe, ToolProbe};
use altshim::plan::{build_plan, choose_routes, RouteError};
use altshim_common::{load_mappings, Mapping};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static ENV_LOCK: Mutex<()> = Mutex::new(());

fn repo_mappings() -> BTreeMap<(String, String), Mapping> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mappings");
    load_mappings(&dir, Path::new("/nonexistent-overrides")).unwrap()
}

// A fixture PATH dir: copies a known Linux exe under a fake tool name.
fn fixture_dir(tag: &str, tools: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("altshim-plan-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for t in tools {
        // Portable stand-in binary (exists on every host the tests build on).
        let src = PathBuf::from(env!("CARGO_BIN_EXE_altshim"));
        std::fs::copy(src, dir.join(format!("{t}.exe"))).unwrap();
    }
    dir
}

fn with_path<T>(dirs: &[&Path], f: impl FnOnce() -> T) -> T {
    let _g = ENV_LOCK.lock().unwrap();
    let old = std::env::var("PATH").unwrap_or_default();
    std::env::set_var(
        "PATH",
        std::env::join_paths(dirs.iter()).unwrap().to_str().unwrap(),
    );
    let out = f();
    std::env::set_var("PATH", old);
    out
}

#[test]
fn probe_finds_installed_tools_on_path() {
    let dir = fixture_dir("probe", &["bun"]);
    let missing = fixture_dir("probe-empty", &[]);
    with_path(&[dir.as_path(), missing.as_path()], || {
        let probes = probe(&["bun", "npm"]);
        let bun = probes.iter().find(|p| p.name == "bun").unwrap();
        assert!(bun.path.is_some(), "bun should resolve");
        let npm = probes.iter().find(|p| p.name == "npm").unwrap();
        assert!(npm.path.is_none(), "npm should be missing");
    });
}

#[test]
fn choose_routes_single_candidate_auto_routes() {
    let tables = repo_mappings();
    let installed = vec![
        ToolProbe { name: "bun".into(), path: Some(PathBuf::from("/x/bun")), version: None },
    ];
    let routes = choose_routes(
        &["npm".to_string()],
        &installed,
        &tables,
        &BTreeMap::new(),
        None,
    )
    .unwrap();
    assert_eq!(routes.get("npm").map(String::as_str), Some("bun"));
}

#[test]
fn choose_routes_multiple_candidates_is_ambiguous_unless_to_flag() {
    let tables = repo_mappings();
    let installed = vec![
        ToolProbe { name: "bun".into(), path: Some(PathBuf::from("/x/bun")), version: None },
        ToolProbe { name: "pnpm".into(), path: Some(PathBuf::from("/x/pnpm")), version: None },
    ];
    let err = choose_routes(&["npm".to_string()], &installed, &tables, &BTreeMap::new(), None)
        .unwrap_err();
    match err {
        RouteError::Ambiguous { name, choices } => {
            assert_eq!(name, "npm");
            let set: BTreeSet<_> = choices.iter().collect();
            assert!(set.contains(&"bun".to_string()) && set.contains(&"pnpm".to_string()));
        }
    }

    let routes = choose_routes(
        &["npm".to_string()],
        &installed,
        &tables,
        &BTreeMap::new(),
        Some("pnpm"),
    )
    .unwrap();
    assert_eq!(routes.get("npm").map(String::as_str), Some("pnpm"));
}

#[test]
fn pin_overrides_to_flag() {
    let tables = repo_mappings();
    let installed = vec![
        ToolProbe { name: "bun".into(), path: Some(PathBuf::from("/x/bun")), version: None },
        ToolProbe { name: "pnpm".into(), path: Some(PathBuf::from("/x/pnpm")), version: None },
    ];
    let mut pins = BTreeMap::new();
    pins.insert("npm".to_string(), "bun".to_string());
    let routes = choose_routes(
        &["npm".to_string()],
        &installed,
        &tables,
        &pins,
        Some("pnpm"),
    )
    .unwrap();
    assert_eq!(routes.get("npm").map(String::as_str), Some("bun"));
}

#[test]
fn build_plan_bun_only_creates_js_entries_and_no_conflicts() {
    let tables = repo_mappings();
    let dir = fixture_dir("plan-bun", &["bun"]);
    let empty = fixture_dir("plan-bun-empty", &[]);
    with_path(&[dir.as_path(), empty.as_path()], || {
        let probes = probe(&["bun", "npm", "pnpm", "yarn", "npx"]);
        let plan = build_plan(&probes, &["npm", "pnpm", "yarn", "npx"], &tables, &BTreeMap::new(), None, true, false, false, &[]).unwrap();
        assert!(plan.conflicts.is_empty());
        assert!(plan.skipped.is_empty(), "skips: {:?}", plan.skipped);
        let mut created: BTreeSet<&str> = plan.create.iter().map(|c| c.entry.target.as_str()).collect();
        created.remove("bunx"); // npx→bun is a forward shim to bunx
        assert_eq!(created, BTreeSet::from(["bun"]));
        let npx = plan.create.iter().find(|c| c.name == "npx").unwrap();
        assert!(matches!(npx.entry.kind, altshim_common::Kind::Forward));
        assert_eq!(npx.entry.target, "bunx");
        let names: BTreeSet<_> = plan_names(&plan).into_iter().collect();
        assert_eq!(names, BTreeSet::from(["npm", "pnpm", "yarn", "npx"].map(String::from)));
        for c in &plan.create {
            if c.name == "npx" {
                continue; // forward shim, see above
            }
            assert!(matches!(c.entry.kind, altshim_common::Kind::Mapped));
            assert_eq!(c.entry.domain, "js");
            assert!(c.entry.table.as_deref().unwrap().contains("[from]"), "table must be inline TOML");
        }
        assert!(!plan.wsl_available);
    });
}

fn plan_names(plan: &altshim::plan::ScanPlan) -> Vec<String> {
    plan.create.iter().map(|c| c.name.clone()).collect()
}

#[test]
fn build_plan_reports_conflicts_for_installed_tools() {
    let tables = repo_mappings();
    let dir = fixture_dir("plan-conflict", &["bun", "npm"]);
    let empty = fixture_dir("plan-conflict-empty", &[]);
    with_path(&[dir.as_path(), empty.as_path()], || {
        let probes = probe(&["bun", "npm", "pnpm", "yarn", "npx"]);
        let plan = build_plan(&probes, &["npm", "pnpm", "yarn", "npx"], &tables, &BTreeMap::new(), Some("bun"), true, false, false, &[]).unwrap();
        assert_eq!(plan.conflicts.len(), 1);
        assert_eq!(plan.conflicts[0].name, "npm");
        assert!(plan.conflicts[0].at.to_string_lossy().contains("npm"));
        assert!(!plan_names(&plan).contains(&"npm".to_string()), "never shim an installed tool");
    });
}

#[test]
fn build_plan_skips_pairs_without_tables_with_hint() {
    let tables = repo_mappings();
    // Only an exotic tool installed: no pair table for npm -> toto.
    let dir = fixture_dir("plan-notable", &["toto"]);
    let empty = fixture_dir("plan-notable-empty", &[]);
    with_path(&[dir.as_path(), empty.as_path()], || {
        let probes = probe(&["toto", "npm", "pnpm", "yarn", "npx"]);
        let plan = build_plan(&probes, &["npm", "pnpm", "yarn", "npx"], &tables, &BTreeMap::new(), None, true, false, false, &[]).unwrap();
        assert!(plan.create.is_empty());
        assert_eq!(plan.skipped.len(), 4);
        for s in &plan.skipped {
            match s.name.as_str() {
                // v0.2.1: names WITH pair tables say which alternatives to
                // install; names WITHOUT any table keep the override hint.
                "npm" | "pnpm" | "yarn" => assert!(
                    s.why.contains("needs one of:"),
                    "hint missing: {}",
                    s.why
                ),
                "npx" => assert!(s.why.contains("bun"), "hint missing: {}", s.why),
                _ => assert!(
                    s.why.contains("no mapping table"),
                    "hint missing: {}",
                    s.why
                ),
            }
        }
    });
}

#[test]
fn wsl_probe_returns_none_when_wsl_absent() {
    // The Linux host has no wsl.exe.
    let _g = ENV_LOCK.lock().unwrap();
    let old = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", "/usr/bin");
    let r = wsl_probe(&["gcc", "make"]);
    std::env::set_var("PATH", old);
    assert!(r.is_none());
}

#[test]
fn explicit_pin_or_to_without_pair_table_is_a_loud_skip() {
    let tables = repo_mappings();
    let dir = fixture_dir("plan-pin", &["bun", "toto"]);
    let empty = fixture_dir("plan-pin-empty", &[]);
    with_path(&[dir.as_path(), empty.as_path()], || {
        let probes = probe(&["bun", "toto", "npm"]);
        // toto is installed but has no (npm, toto) pair table — an explicit
        // pin must surface as a loud skip, not a silent auto-route to bun.
        let mut pins = BTreeMap::new();
        pins.insert("npm".to_string(), "toto".to_string());
        let plan = build_plan(&probes, &["npm"], &tables, &pins, None, true, false, false, &[]).unwrap();
        let skip = plan
            .skipped
            .iter()
            .find(|s| s.name == "npm")
            .expect("explicit pin without pair table must be a loud skip");
        assert!(
            skip.why.contains("no npm → toto pair table"),
            "why: {}",
            skip.why
        );
        assert!(skip.why.contains("overrides"), "hint missing: {}", skip.why);
        assert!(
            plan.create.iter().all(|c| c.name != "npm"),
            "must not silently auto-route a pinned name: {:?}",
            plan.create
        );

        // Same for an explicit --to.
        let plan = build_plan(&probes, &["npm"], &tables, &BTreeMap::new(), Some("toto"), true, false, false, &[]).unwrap();
        let skip = plan
            .skipped
            .iter()
            .find(|s| s.name == "npm")
            .expect("explicit --to without pair table must be a loud skip");
        assert!(skip.why.contains("pair table"), "why: {}", skip.why);

        // A --to naming an uninstalled tool is loud too.
        let plan = build_plan(&probes, &["npm"], &tables, &BTreeMap::new(), Some("uv"), true, false, false, &[]).unwrap();
        let skip = plan.skipped.iter().find(|s| s.name == "npm").unwrap();
        assert!(
            skip.why.contains("uv is not installed"),
            "why: {}",
            skip.why
        );
    });
}

// v0.2.1 defect 1: skip messages must be domain-correct and actionable.
// pip is a *from*-tool in the python domain; it must never appear as a
// routing target for js names ("no mapping for npm → pip" must be
// impossible), and the message must say what to install instead.
#[test]
fn skip_messages_are_domain_correct_and_actionable() {
    let tables = repo_mappings();
    let mut probes: Vec<ToolProbe> = ["npm", "pnpm", "yarn", "npx", "virtualenv", "venv"]
        .iter()
        .map(|n| ToolProbe { name: (*n).to_string(), path: None, version: None })
        .collect();
    probes.push(ToolProbe {
        name: "pip".into(),
        path: Some(PathBuf::from("/x/pip")),
        version: None,
    });
    let plan = build_plan(
        &probes,
        &["npm", "pnpm", "yarn", "npx", "virtualenv", "venv", "pip"],
        &tables,
        &BTreeMap::new(),
        None,
        false,
        false,
        false,
        &[],
    )
    .unwrap();

    let npm = plan.skipped.iter().find(|s| s.name == "npm").unwrap();
    assert!(
        npm.why.contains("bun, pnpm, yarn"),
        "npm skip must name the js alternatives, got: {}",
        npm.why
    );
    assert!(
        !npm.why.contains("pip"),
        "pip must not appear as an npm target, got: {}",
        npm.why
    );
    assert!(
        npm.why.contains("re-run altshim scan --apply"),
        "npm skip must be actionable, got: {}",
        npm.why
    );

    let venv = plan.skipped.iter().find(|s| s.name == "venv").unwrap();
    assert!(
        venv.why.contains("uv"),
        "venv skip must name uv, got: {}",
        venv.why
    );

    // pip itself is a conflict (installed, in shim_names, no --force)
    assert!(plan.conflicts.iter().any(|c| c.name == "pip"));
    assert!(plan.create.is_empty(), "nothing routable with only pip installed");
}

// v0.3.2: an explicit pin overrides the conflict gate — mapping a natively
// installed tool (pip -> uv) creates the shim and shadows the installed one.
#[test]
fn pin_overrides_conflict_gate_for_installed_name() {
    let tables = repo_mappings();
    let probes = vec![
        ToolProbe { name: "pip".into(), path: Some(PathBuf::from("/x/pip")), version: None },
        ToolProbe { name: "uv".into(), path: Some(PathBuf::from("/x/uv")), version: None },
    ];
    let mut pins = BTreeMap::new();
    pins.insert("pip".to_string(), "uv".to_string());
    let plan = build_plan(
        &probes,
        &["pip", "virtualenv", "venv"],
        &tables,
        &pins,
        None,
        false,
        false,
        false, // force = false: the pin alone must be enough
        &[],
    )
    .unwrap();
    assert!(
        plan.create.iter().any(|c| c.name == "pip" && c.entry.target == "uv"),
        "pinned installed name must be shimmed: {:?}",
        plan.create
    );
    assert!(
        !plan.conflicts.iter().any(|c| c.name == "pip"),
        "pinned name must not be reported as a conflict: {:?}",
        plan.conflicts
    );
    // unpinned installed names are still conflicts
    let probes2 = vec![
        ToolProbe { name: "pip".into(), path: Some(PathBuf::from("/x/pip")), version: None },
        ToolProbe { name: "uv".into(), path: Some(PathBuf::from("/x/uv")), version: None },
    ];
    let plan2 = build_plan(&probes2, &["pip"], &tables, &BTreeMap::new(), None, false, false, false, &[]).unwrap();
    assert!(plan2.conflicts.iter().any(|c| c.name == "pip"));
}
