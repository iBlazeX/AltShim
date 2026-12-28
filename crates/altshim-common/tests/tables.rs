use altshim_common::{load_mappings, CommonError, Mapping};
use std::path::Path;

#[test]
fn parses_design_doc_npm_bun_example() {
    let m = Mapping::parse(include_str!("fixtures/mappings/npm/bun.toml")).unwrap();
    assert_eq!(m.from, "npm");
    assert_eq!(m.to_command, "bun");
    assert_eq!(m.to_prefix, None);
    assert_eq!(m.verbs["install"], "install");
    assert_eq!(m.verbs["ci"], "ci");
    assert_eq!(m.verbs["test"], "run test");
    assert_eq!(m.verbs["exec"], "x");
    assert!(m.no_equivalent.contains(&"config".to_string()));
    assert_eq!(m.divergence_notices.len(), 2);
}

#[test]
fn overrides_win_per_pair() {
    let maps = load_mappings(
        Path::new("tests/fixtures/mappings"),
        Path::new("tests/fixtures/overrides"),
    )
    .unwrap();
    let bun = &maps[&("npm".to_string(), "bun".to_string())];
    assert_eq!(bun.verbs["uninstall"], "user-value");
    // User file replaced the shipped one entirely: shipped-only verbs are gone.
    assert!(!bun.verbs.contains_key("test"));

    // Shipped pair untouched: pairs are independent, npm/bun does not shadow npm/pnpm.
    let pnpm = &maps[&("npm".to_string(), "pnpm".to_string())];
    assert_eq!(pnpm.verbs["install"], "add");
    assert_eq!(maps.len(), 2);
}

#[test]
fn empty_verb_value_is_a_parse_error() {
    let err = Mapping::parse(
        "[from]\nname = \"npm\"\n[to]\ncommand = \"bun\"\n[verbs]\ninstall = \"\"\n",
    )
    .unwrap_err();
    assert!(err.to_string().contains("empty"), "got: {err}");
}

#[test]
fn to_prefix_is_parsed() {
    let m = Mapping::parse(
        "[from]\nname = \"pip\"\n[to]\ncommand = \"uv\"\nprefix = \"pip\"\n[verbs]\ninstall = \"install\"\n",
    )
    .unwrap();
    assert_eq!(m.to_prefix.as_deref(), Some("pip"));
}

#[test]
fn missing_verb_table_is_an_error() {
    let err = Mapping::parse("[from]\nname = \"npm\"\n[to]\ncommand = \"bun\"\n").unwrap_err();
    assert!(err.to_string().contains("verbs"), "got: {err}");
}

#[test]
fn error_type_is_debuggable() {
    let e = CommonError::Parse("x".into());
    assert!(format!("{e:?}").contains("Parse"));
}
