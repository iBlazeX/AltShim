use altshim_common::Mapping;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn mappings_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../mappings")
        .canonicalize()
        .expect("mappings/ exists at repo root")
}

fn snapshot(name: &str) -> BTreeSet<String> {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/fixtures/help-snapshots/{name}")),
    )
    .unwrap_or_else(|_| panic!("snapshot {name} exists"));
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

fn parse_file(p: &Path) -> Mapping {
    Mapping::parse(&fs::read_to_string(p).unwrap_or_else(|e| panic!("read {p:?}: {e}")))
        .unwrap_or_else(|e| panic!("parse {p:?}: {e}"))
}

#[test]
fn all_15_pairs_parse_and_keys_match_location() {
    let mut count = 0usize;
    for from_dir in fs::read_dir(mappings_dir()).unwrap() {
        let from_dir = from_dir.unwrap();
        let from_name = from_dir.file_name().to_string_lossy().into_owned();
        for file in fs::read_dir(from_dir.path()).unwrap() {
            let file = file.unwrap();
            let m = parse_file(&file.path());
            assert_eq!(m.from, from_name, "table {:?} lies about its [from]", file.path());
            count += 1;
        }
    }
    assert_eq!(count, 15, "expected 15 shipped pair tables");
}

#[test]
fn npm_bun_maps_ci_and_has_no_npx_verb() {
    let m = parse_file(&mappings_dir().join("npm/bun.toml"));
    assert_eq!(m.verbs["ci"], "ci");
    assert!(!m.verbs.contains_key("npx"), "npx is its own shim, not a verb");
    assert!(!m.verbs.contains_key("npx-sub"));
}

#[test]
fn virtualenv_uv_never_passes_dash_c_blindly() {
    let m = parse_file(&mappings_dir().join("virtualenv/uv.toml"));
    assert!(!m.verbs.contains_key("-c"), "-c must not pass through");
    assert!(m.no_equivalent.iter().any(|f| f == "--copies" || f == "-c"));
}

#[test]
fn pip_uv_uses_pip_prefix() {
    let m = parse_file(&mappings_dir().join("pip/uv.toml"));
    assert_eq!(m.to_prefix.as_deref(), Some("pip"));
}

#[test]
fn npm_tables_verb_keys_resolve_against_npm_snapshot() {
    let npm_verbs = snapshot("npm.txt");
    for file in fs::read_dir(mappings_dir().join("npm")).unwrap() {
        let file = file.unwrap();
        let m = parse_file(&file.path());
        for verb in m.verbs.keys() {
            let head = verb.split(' ').next().unwrap();
            assert!(
                npm_verbs.contains(head),
                "{:?}: verb '{head}' not in npm help snapshot",
                file.path()
            );
        }
    }
}

#[test]
fn python_mapped_outputs_resolve_against_uv_snapshots() {
    let uv_pip = snapshot("pip.txt");
    let m = parse_file(&mappings_dir().join("pip/uv.toml"));
    for to in m.verbs.values() {
        let head = to.split(' ').next().unwrap();
        assert!(uv_pip.contains(head), "uv pip has no '{head}' subcommand");
    }

    let uv_venv = snapshot("uv-venv.txt");
    for pair in ["virtualenv/uv.toml", "venv/uv.toml"] {
        let m = parse_file(&mappings_dir().join(pair));
        for to in m.verbs.values() {
            let head = to.split(' ').next().unwrap();
            assert!(uv_venv.contains(head), "{pair}: uv venv has no '{head}' flag");
        }
    }
}
