use crate::detect::ToolProbe;
use altshim_common::{Kind, Mapping, ShimEntry};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum RouteError {
    Ambiguous { name: String, choices: Vec<String> },
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RouteError::Ambiguous { name, choices } => write!(
                f,
                "ambiguous route for {name}: multiple alternatives installed ({}); pick one with --to <tool> or pin it in ~/.altshim/config.toml",
                choices.join(", ")
            ),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CreateEntry {
    pub name: String,
    pub entry: ShimEntry,
}

#[derive(Debug, Clone)]
pub struct Conflict {
    pub name: String,
    pub at: PathBuf,
}

#[derive(Debug, Clone)]
pub struct Skip {
    pub name: String,
    pub why: String,
}

#[derive(Debug, Clone)]
pub struct ScanPlan {
    pub create: Vec<CreateEntry>,
    pub conflicts: Vec<Conflict>,
    pub skipped: Vec<Skip>,
    pub path_missing: bool,
    pub wsl_available: bool,
}

// Design §6 rule 2: pin wins → --to wins → single candidate auto-routes →
// multiple candidates → Ambiguous → zero usable candidates → not routed
// (build_plan turns that into a Skip).
pub fn choose_routes(
    missing: &[String],
    installed: &[ToolProbe],
    tables: &BTreeMap<(String, String), Mapping>,
    pins: &BTreeMap<String, String>,
    to_flag: Option<&str>,
) -> Result<BTreeMap<String, String>, RouteError> {
    let mut routes = BTreeMap::new();
    for name in missing {
        let has_table = |t: &str| tables.contains_key(&(name.clone(), t.to_string()));
        let mut candidates: Vec<String> = installed
            .iter()
            .map(|t| t.name.clone())
            .filter(|t| has_table(t))
            .collect();
        // npx has no pair tables and only routes to bun (bunx): routing it to
        // other JS tools would forward `npx pkg` to `pnpm pkg` — a mis-execution.
        if name == "npx" {
            candidates = if installed.iter().any(|t| t.name == "bun") {
                vec!["bun".to_string()]
            } else {
                Vec::new()
            };
        }
        let npx_ok = |t: &str| name == "npx" && t == "bun";
        let chosen = if let Some(pin) =
            pins.get(name).filter(|p| has_table(p) || npx_ok(p))
        {
            Some(pin.clone())
        } else if let Some(to) = to_flag
            .filter(|t| installed.iter().any(|i| i.name == *t))
            .filter(|t| has_table(t) || npx_ok(t))
        {
            Some(to.to_string())
        } else if candidates.len() == 1 {
            Some(candidates[0].clone())
        } else if candidates.is_empty() {
            None
        } else {
            return Err(RouteError::Ambiguous {
                name: name.clone(),
                choices: candidates,
            });
        };
        if let Some(c) = chosen {
            routes.insert(name.clone(), c);
        }
    }
    Ok(routes)
}

pub fn build_plan(
    probes: &[ToolProbe],
    shim_names: &[&str],
    tables: &BTreeMap<(String, String), Mapping>,
    pins: &BTreeMap<String, String>,
    to_flag: Option<&str>,
    path_missing: bool,
    wsl_available: bool,
    force: bool,
    wsl_tools: &[String],
) -> Result<ScanPlan, RouteError> {
    let mut conflicts = Vec::new();
    let mut missing = Vec::new();
    for p in probes {
        if !shim_names.contains(&p.name.as_str()) {
            continue; // alternative tools (bun, uv, …) are candidates, never shims
        }
        // A pinned name overrides the conflict gate (v0.3.2): the guided
        // map flow lets the user explicitly shadow a natively installed
        // tool (e.g. pip -> uv). Unpinned installed names stay conflicts.
        let pinned = pins.contains_key(&p.name);
        match &p.path {
            Some(at) if !force && !pinned => conflicts.push(Conflict {
                name: p.name.clone(),
                at: at.clone(),
            }),
            // --force or explicit pin: a conflicted name is routed and shimmed
            _ => missing.push(p.name.clone()),
        }
    }
    let installed: Vec<ToolProbe> =
        probes.iter().filter(|p| p.path.is_some()).cloned().collect();
    let routes = choose_routes(&missing, &installed, tables, pins, to_flag)?;
    let mut create = Vec::new();
    let mut skipped = Vec::new();
    // WSL domain (spec §5): tools discovered in the default distro become
    // wsl-kind shims; the automount root is cached per entry (default /mnt).
    for t in wsl_tools {
        if shim_names.contains(&t.as_str()) {
            create.push(CreateEntry {
                name: t.clone(),
                entry: ShimEntry {
                    kind: Kind::Wsl,
                    target: t.clone(),
                    domain: "wsl".into(),
                    table: None,
                    extra: None,
                    version: String::new(),
                    strict: None,
                },
            });
        }
    }
    for name in missing {
        // Loud routing (minor #8): an explicit pin or --to that did not win
        // is a loud Skip with the override hint — never a silent fallback to
        // auto-routing.
        let explicit = pins.get(&name).cloned().or_else(|| to_flag.map(str::to_string));
        let explicit_lost = explicit
            .filter(|w| routes.get(&name).map(String::as_str) != Some(w.as_str()));
        if let Some(want) = explicit_lost {
            let why = if installed.iter().any(|t| t.name == want) {
                format!("no {name} → {want} pair table — add ~/.altshim/overrides/{name}/{want}.toml")
            } else {
                format!("{want} is not installed — install it or clear the pin/--to")
            };
            skipped.push(Skip { name, why });
            continue;
        }
        if let Some(target) = routes.get(&name) {
            let entry = if name == "npx" {
                // npx is a passthrough shim; only bun (bunx) is routed —
                // other targets would need dlx/exec insertion, which v1 does
                // not implement (ruling: npx routes only to bun).
                let tgt = if target == "bun" { "bunx".to_string() } else { target.clone() };
                ShimEntry {
                    kind: Kind::Forward,
                    target: tgt,
                    domain: "js".into(),
                    table: None,
                    extra: None,
                    version: String::new(),
                    strict: None,
                }
            } else {
                let table = &tables[&(name.clone(), target.clone())];
                ShimEntry {
                    kind: Kind::Mapped,
                    target: target.clone(),
                    domain: "js".into(),
                    table: Some(table.raw.clone()),
                    extra: None,
                    version: String::new(),
                    strict: None,
                }
            };
            create.push(CreateEntry {
                name: name.clone(),
                entry,
            });
        } else {
            // Domain-correct, actionable skip message: name the tool's valid
            // routing targets (from the pair tables), never unrelated
            // installed tools (v0.2.1 defect 1 — "no mapping for npm → pip"
            // was nonsense and unactionable).
            let mut valid_targets: Vec<String> = tables
                .keys()
                .filter(|(from, t)| *from == name && *t != name) // never route a tool to itself
                .map(|(_, t)| t.clone())
                .collect();
            valid_targets.sort();
            valid_targets.dedup();
            if name == "npx" {
                // npx has no pair tables; its only real route is bun (bunx).
                valid_targets = vec!["bun".to_string()];
            }
            let why = if valid_targets.is_empty() {
                format!("no mapping table for {name} — add ~/.altshim/overrides/{name}/<target>.toml")
            } else {
                format!(
                    "no installed alternative for {name} (needs one of: {}) — install one, then re-run altshim scan --apply",
                    valid_targets.join(", ")
                )
            };
            skipped.push(Skip { name: name.clone(), why });
        }
    }
    Ok(ScanPlan {
        create,
        conflicts,
        skipped,
        path_missing,
        wsl_available,
    })
}
