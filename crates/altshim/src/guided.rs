//! Guided mapping flow (v0.3): vite-style, one question per domain.
//! The prompt function is injectable so tests can script the answers.

use altshim::detect::ToolProbe;
use std::collections::BTreeMap;

#[derive(Default, Debug, PartialEq)]
pub struct MapChoices {
    /// shim name → chosen target (self-routes excluded)
    pub routes: BTreeMap<String, String>,
    pub wsl_domain: bool,
}

pub struct Groups {
    /// (display name, shim names routed together, possible targets)
    pub js: (&'static str, Vec<&'static str>, Vec<&'static str>),
    pub python: (&'static str, Vec<&'static str>, Vec<&'static str>),
}

pub fn groups() -> Groups {
    Groups {
    js: (
        "JavaScript package managers",
        vec!["npm", "pnpm", "yarn", "npx"],
        vec!["bun", "pnpm", "yarn", "npm"],
    ),
    python: (
        "Python tooling",
        vec!["virtualenv", "venv", "pip"],
        vec!["uv", "pip"],
    ),
    }
}

fn installed_version<'a>(probes: &'a [ToolProbe], name: &str) -> Option<&'a str> {
    probes
        .iter()
        .find(|p| p.name == name && p.path.is_some())
        .and_then(|p| p.version.as_deref())
}

/// Build the guided questions. `prompt` receives the full question (with
/// numbered options) and returns the raw answer string.
pub fn collect_choices(
    prompt: &dyn Fn(&str) -> String,
    probes: &[ToolProbe],
    _tables: &std::collections::BTreeMap<(String, String), altshim_common::Mapping>,
) -> MapChoices {
    let mut out = MapChoices::default();

    // JavaScript group: one tool for npm/pnpm/yarn (npx only ever routes to
    // bun, per the v0.2 ruling).
    {
        let (label, names, targets) = &groups().js;
        let mut q = format!("Map {} ({}) to:\n", label, names.join(", "));
        let mut ordered: Vec<&&str> = targets.iter().collect();
        // installed candidates first
        ordered.sort_by_key(|t| match installed_version(probes, t) {
            Some(_) => 0,
            None => 1,
        });
        for (i, t) in ordered.iter().enumerate() {
            match installed_version(probes, t) {
                Some(v) => q.push_str(&format!("  [{}] {} (installed {})\n", i + 1, t, v)),
                None => q.push_str(&format!("  [{}] {} (not installed)\n", i + 1, t)),
            }
        }
        q.push_str("  [s] skip -- do not map these");
        let ans = prompt(&q);
        let idx: Option<usize> = ans.trim().parse().ok();
        if let Some(i) = idx {
            if i >= 1 && i <= ordered.len() {
                let target: &str = ordered[i - 1];
                for n in names {
                    // never route a tool to itself; npx only ever routes to bun
                    if *n == target {
                        continue;
                    }
                    if *n == "npx" && target != "bun" {
                        continue;
                    }
                    out.routes.insert(n.to_string(), target.to_string());
                }
            }
        }
    }

    // Python group: virtualenv/venv → uv (pip is usually native; if missing
    // it is routable like the rest).
    {
        let (label, names, targets) = &groups().python;
        let routable: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| installed_version(probes, n).is_none())
            .collect();
        if !routable.is_empty() {
            let mut q = format!("Map {} ({}) to:\n", label, routable.join(", "));
            let mut ordered: Vec<&&str> = targets.iter().collect();
            ordered.sort_by_key(|t| match installed_version(probes, t) {
                Some(_) => 0,
                None => 1,
            });
            for (i, t) in ordered.iter().enumerate() {
                match installed_version(probes, t) {
                    Some(v) => q.push_str(&format!("  [{}] {} (installed {})\n", i + 1, t, v)),
                    None => q.push_str(&format!("  [{}] {} (not installed)\n", i + 1, t)),
                }
            }
            q.push_str("  [s] skip -- do not map these");
            let ans = prompt(&q);
            let idx: Option<usize> = ans.trim().parse().ok();
            if let Some(i) = idx {
                if i >= 1 && i <= ordered.len() {
                    let target: &str = ordered[i - 1];
                    for n in &routable {
                        if *n != target {
                            out.routes.insert(n.to_string(), target.to_string());
                        }
                    }
                }
            }
        }
    }

    // WSL as a question, not a menu option (v0.3).
    out.wsl_domain = prompt("Shim linux tools from WSL (gcc, make, python3)? [y/N]")
        .trim()
        .eq_ignore_ascii_case("y");

    out
}

/// Keep only choices whose target has a pair table from the shim name —
/// the same validation choose_routes applies to pins.
pub fn valid_routes(
    choices: &MapChoices,
    tables: &std::collections::BTreeMap<(String, String), altshim_common::Mapping>,
) -> BTreeMap<String, String> {
    choices
        .routes
        .iter()
        .filter(|(name, target)| {
            tables.contains_key(&((*name).clone(), (*target).clone()))
                || (*name == "npx" && target.as_str() == "bun")
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}
