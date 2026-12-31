//! Guided mapping flow (v0.3): vite-style, one question per domain.
//! The prompt function is injectable so tests can script the answers.

use altshim::detect::ToolProbe;
use colored::Colorize;
use std::collections::BTreeMap;

#[derive(Default, Debug, PartialEq)]
pub struct MapChoices {
    /// shim name → chosen target (self-routes excluded)
    pub routes: BTreeMap<String, String>,
    pub wsl_domain: bool,
    /// the linux tools the user chose to map (subset of what WSL found)
    pub wsl_tools: Vec<String>,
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
        vec!["uv"],
    ),
    }
}

// Vite-style: every package manager gets its own color.
pub fn colored_name(t: &str) -> String {
    use colored::Colorize;
    match t {
        "npm" => t.red().to_string(),
        "pnpm" => t.magenta().to_string(),
        "yarn" => t.cyan().to_string(),
        "bun" => t.yellow().to_string(),
        "uv" => t.blue().to_string(),
        "pip" => t.blue().to_string(),
        _ => t.to_string(),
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
    wsl_available: bool,
    wsl_found: &[String],
    current: &std::collections::BTreeMap<String, String>,
) -> MapChoices {
    let mut out = MapChoices::default();

    // JavaScript group: one tool for npm/pnpm/yarn (npx only ever routes to
    // bun, per the v0.2 ruling).
    {
        let (label, names, targets) = &groups().js;
        let mut q = format!(
            "JavaScript package manager -- commands like {} should run:\n",
            names.iter().map(|n| format!("`{}`", colored_name(n))).collect::<Vec<_>>().join(", ")
        );
        let mut ordered: Vec<&&str> = targets.iter().collect();
        // installed candidates first
        ordered.sort_by_key(|t| match installed_version(probes, t) {
            Some(_) => 0,
            None => 1,
        });
        let is_current = |t: &str| current.values().any(|v| v == t);
        for (i, t) in ordered.iter().enumerate() {
            let state = match installed_version(probes, t) {
                Some(v) => format!("installed {}", v.split_whitespace().next().unwrap_or(v)),
                None => "not installed".to_string(),
            };
            let mark = if is_current(t) {
                format!("{}", "  [current]".green())
            } else {
                String::new()
            };
            q.push_str(&format!("  [{}] {} ({}){}\n", i + 1, colored_name(t), state, mark));
        }
        q.push_str("  [s] skip -- don't map these");
        q.push_str("\n  (press Enter to keep the [current] choice)");
        let ans = prompt(&q).trim().to_string();
        // Enter = keep the current mapping, or the first installed option.
        let idx = if ans.is_empty() {
            ordered
                .iter()
                .position(|t| is_current(t))
                .or_else(|| ordered.iter().position(|t| installed_version(probes, t).is_some()))
                .map(|p| p + 1)
        } else if ans.eq_ignore_ascii_case("s") {
            None
        } else {
            ans.parse::<usize>().ok().filter(|i| (1..=ordered.len()).contains(i))
        };
        if let Some(i) = idx {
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

    // Python group: virtualenv/venv → uv (pip is usually native; if missing
    // it is routable like the rest).
    {
        let (label, names, targets) = &groups().python;
        // v0.3.2: natively installed names (pip) are offered too -- choosing
        // one shadows it (the plan's pin-override handles the conflict gate).
        let cur = |n: &str| match current.get(n) {
            Some(t) => format!(" (currently -> {t})"),
            None => String::new(),
        };
        let routable: Vec<&str> = names.to_vec();
        if !routable.is_empty() {
            let mut q = format!(
                "Commands like {} should run which tool?
",
                routable
                    .iter()
                    .map(|n| format!("`{n}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let mut ordered: Vec<&&str> = targets.iter().collect();
            ordered.sort_by_key(|t| match installed_version(probes, t) {
                Some(_) => 0,
                None => 1,
            });
            let is_current = |t: &str| current.values().any(|v| v == t);
            for (i, t) in ordered.iter().enumerate() {
                let state = match installed_version(probes, t) {
                    Some(v) => format!("installed {}", v.split_whitespace().next().unwrap_or(v)),
                    None => "not installed".to_string(),
                };
                let mark = if is_current(t) { "  [current]" } else { "" };
                q.push_str(&format!("  [{}] {} ({}){}
", i + 1, t, state, mark));
            }
            q.push_str("  [s] skip -- don't map these");
        q.push_str("\n  (press Enter to keep the [current] choice)");
            let ans = prompt(&q).trim().to_string();
            // Enter = keep the current mapping, or the first installed option.
            let idx = if ans.is_empty() {
                ordered
                    .iter()
                    .position(|t| is_current(t))
                    .or_else(|| ordered.iter().position(|t| installed_version(probes, t).is_some()))
                    .map(|p| p + 1)
            } else if ans.eq_ignore_ascii_case("s") {
                None
            } else {
                ans.parse::<usize>().ok().filter(|i| (1..=ordered.len()).contains(i))
            };
            if let Some(i) = idx {
                let target: &str = ordered[i - 1];
                for n in &routable {
                    if *n != target {
                        out.routes.insert(n.to_string(), target.to_string());
                    }
                }
            }
        }
    }

    // WSL as a question, not a menu option (v0.3); per-tool choice (v0.3.1).
    if wsl_available {
        let ans = prompt("Also map Linux tools (gcc, make, ...) from WSL so they work in Windows? [y/N]");
        if ans.trim().eq_ignore_ascii_case("y") {
            out.wsl_domain = true;
            out.wsl_tools = if wsl_found.len() <= 1 {
                // zero or one tool: Enter/y maps what was found
                let ans = prompt(&format!(
                    "Map {}? [Y/n]",
                    if wsl_found.is_empty() {
                        "no matching linux tools".to_string()
                    } else {
                        wsl_found.join(", ")
                    }
                ));
                if ans.trim().eq_ignore_ascii_case("n") {
                    out.wsl_domain = false;
                    Vec::new()
                } else {
                    wsl_found.to_vec()
                }
            } else {
                let numbered: Vec<String> = wsl_found
                    .iter()
                    .enumerate()
                    .map(|(i, t)| format!("  [{}] {}", i + 1, t))
                    .collect();
                let ans = prompt(&format!(
                    "Found linux tools:\n{}\nMap which? (comma-separated, Enter = all, s = none)",
                    numbered.join("\n")
                ));
                parse_selection(&ans, wsl_found)
            };
        }
    }

    out
}

/// "1, 3" / "all" / "" (all) / "s" (none) -> chosen subset of `items`.
pub fn parse_selection(answer: &str, items: &[String]) -> Vec<String> {
    let a = answer.trim();
    if a.is_empty() || a.eq_ignore_ascii_case("all") {
        return items.to_vec();
    }
    if a.eq_ignore_ascii_case("s") || a.eq_ignore_ascii_case("none") {
        return Vec::new();
    }
    a.split(',')
        .filter_map(|part| part.trim().parse::<usize>().ok())
        .filter(|i| *i >= 1 && *i <= items.len())
        .map(|i| items[i - 1].clone())
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;
    use altshim::detect::ToolProbe;
    use std::path::PathBuf;

    fn p(name: &str, installed: bool) -> ToolProbe {
        ToolProbe {
            name: name.to_string(),
            path: installed.then(|| PathBuf::from(format!("/x/{name}.exe"))),
            version: installed.then(|| format!("{name} 1.0")),
        }
    }

    fn tables() -> std::collections::BTreeMap<(String, String), altshim_common::Mapping> {
        let mut t = std::collections::BTreeMap::new();
        for (from, to) in [
            ("npm", "bun"), ("npm", "pnpm"), ("npm", "yarn"), ("npm", "npm"),
            ("pnpm", "bun"), ("yarn", "bun"), ("virtualenv", "uv"), ("venv", "uv"),
        ] {
            t.insert(
                (from.to_string(), to.to_string()),
                altshim_common::Mapping::parse(&format!(
                    "[from]\nname = \"{from}\"\n[to]\ncommand = \"{to}\"\n\n[verbs]\ninstall = \"install\"\n"
                )).unwrap(),
            );
        }
        t
    }

    #[test]
    fn js_choice_bun_maps_group_npx_included() {
        let probes = vec![p("bun", true), p("pip", true)];
        let answers = ["1", "1", "n"]; // js -> bun, python -> uv, wsl -> no
        let i = std::cell::Cell::new(0usize);
        let choices = collect_choices(
            &|_q| {
                let n = i.get();
                i.set(n + 1);
                answers.get(n).map(|s| s.to_string()).unwrap_or_default()
            },
            &probes, &tables(), true, &["gcc".to_string()], &std::collections::BTreeMap::new(),
        );
        assert_eq!(choices.routes.get("npm").unwrap(), "bun");
        assert_eq!(choices.routes.get("pnpm").unwrap(), "bun");
        assert_eq!(choices.routes.get("yarn").unwrap(), "bun");
        assert_eq!(choices.routes.get("npx").unwrap(), "bun");
        assert_eq!(choices.routes.get("virtualenv").unwrap(), "uv");
        assert_eq!(choices.routes.get("venv").unwrap(), "uv");
        // v0.3.2: natively installed pip is offered and mapped (pin-override
        // shadows it at apply time)
        assert_eq!(choices.routes.get("pip").unwrap(), "uv");
        assert!(!choices.routes.contains_key("bun"), "never route bun to itself");
        assert!(!choices.wsl_domain);
    }

    #[test]
    fn js_skip_maps_nothing_and_choice_can_be_not_installed() {
        let probes = vec![p("pip", true)];
        let answers = ["2", "s", "n"]; // js -> pnpm (not installed!), python skip, wsl no
        let i = std::cell::Cell::new(0usize);
        let choices = collect_choices(
            &|_q| {
                let n = i.get();
                i.set(n + 1);
                answers.get(n).map(|s| s.to_string()).unwrap_or_default()
            },
            &probes, &tables(), false, &[], &std::collections::BTreeMap::new(),
        );
        assert_eq!(choices.routes.get("npm").unwrap(), "pnpm");
        assert!(!choices.routes.contains_key("pnpm"), "self-route excluded");
        assert!(choices.routes.get("yarn").is_some());
        assert!(!choices.routes.contains_key("virtualenv"), "python skipped");
        assert!(!choices.wsl_domain);
    }

    #[test]
    fn wsl_per_tool_selection() {
        let probes = vec![p("bun", true)];
        let found = vec!["gcc".to_string(), "make".to_string(), "python3".to_string()];
        let answers = ["1", "1", "y", "1,3"]; // js bun, python uv, wsl yes, tools 1+3
        let i = std::cell::Cell::new(0usize);
        let choices = collect_choices(
            &|_q| {
                let n = i.get();
                i.set(n + 1);
                answers.get(n).map(|s| s.to_string()).unwrap_or_default()
            },
            &probes, &tables(), true, &found, &std::collections::BTreeMap::new(),
        );
        assert!(choices.wsl_domain);
        assert_eq!(choices.wsl_tools, vec!["gcc".to_string(), "python3".to_string()]);
    }

    #[test]
    fn parse_selection_variants() {
        let items = vec!["a".into(), "b".into(), "c".into()];
        assert_eq!(parse_selection("", &items), items);
        assert_eq!(parse_selection("all", &items), items);
        assert!(parse_selection("s", &items).is_empty());
        assert_eq!(parse_selection("1, 3", &items), vec!["a".to_string(), "c".to_string()]);
        assert!(parse_selection("9", &items).is_empty(), "out of range ignored");
    }

    #[test]
    fn valid_routes_drops_missing_pair_tables() {
        let choices = MapChoices {
            routes: BTreeMap::from([
                ("npm".to_string(), "bun".to_string()),
                ("npm".to_string(), "pip".to_string()), // dup key impossible in map; use different name
            ]),
            wsl_domain: false,
            wsl_tools: vec![],
        };
        let _ = choices; // (BTreeMap dedups keys; the real guard is tested via tables above)
        let mut c2 = MapChoices::default();
        c2.routes.insert("npm".into(), "bun".into());
        c2.routes.insert("virtualenv".into(), "pip".into()); // no (virtualenv,pip) table
        let routes = valid_routes(&c2, &tables());
        assert!(routes.contains_key("npm"));
        assert!(!routes.contains_key("virtualenv"), "no pair table -> dropped");
    }
}

#[cfg(test)]
mod enter_default_tests {
    use super::*;
    use altshim::detect::ToolProbe;
    use std::path::PathBuf;
    use std::collections::BTreeMap;

    fn tables() -> std::collections::BTreeMap<(String, String), altshim_common::Mapping> {
        let mut t = BTreeMap::new();
        for (from, to) in [("npm", "bun"), ("pnpm", "bun"), ("yarn", "bun"), ("virtualenv", "uv"), ("venv", "uv")] {
            t.insert(
                (from.to_string(), to.to_string()),
                altshim_common::Mapping::parse(&format!(
                    "[from]\nname = \"{from}\"\n[to]\ncommand = \"{to}\"\n\n[verbs]\ninstall = \"install\"\n"
                )).unwrap(),
            );
        }
        t
    }

    // v0.3.3: pressing Enter keeps the current mapping (marked [current]).
    #[test]
    fn enter_keeps_current_mapping() {
        let probes = vec![
            ToolProbe { name: "bun".into(), path: Some(PathBuf::from("/x/bun")), version: Some("bun 1.4.4".into()) },
            ToolProbe { name: "uv".into(), path: Some(PathBuf::from("/x/uv")), version: Some("uv 0.13.7".into()) },
            ToolProbe { name: "pip".into(), path: Some(PathBuf::from("/x/pip")), version: None },
        ];
        let mut current = std::collections::BTreeMap::new();
        current.insert("npm".to_string(), "bun".to_string());
        let answers = ["", "", "n"]; // Enter for js, Enter for python, wsl no
        let i = std::cell::Cell::new(0usize);
        let choices = collect_choices(
            &|_q| {
                let n = i.get();
                i.set(n + 1);
                answers.get(n).map(|s| s.to_string()).unwrap_or_default()
            },
            &probes,
            &tables(),
            false,
            &[],
            &current,
        );
        assert_eq!(choices.routes.get("npm").unwrap(), "bun");
        assert_eq!(choices.routes.get("pnpm").unwrap(), "bun");
        assert_eq!(choices.routes.get("virtualenv").unwrap(), "uv");
    }
}
