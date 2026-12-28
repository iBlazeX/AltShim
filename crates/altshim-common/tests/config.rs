use altshim_common::{Kind, ShimConfig};
use std::path::Path;

#[test]
fn parses_fixture_with_all_three_kinds() {
    let cfg = ShimConfig::load(Path::new("tests/fixtures/shims.toml")).unwrap();
    assert_eq!(cfg.shims.len(), 3);

    let npm = &cfg.shims["npm"];
    assert!(matches!(npm.kind, Kind::Mapped));
    assert_eq!(npm.target, "bun");
    assert_eq!(npm.domain, "js");
    assert_eq!(npm.table.as_deref(), Some("npm"));
    assert!(npm.extra.is_none());

    let make = &cfg.shims["make"];
    assert!(matches!(make.kind, Kind::Forward));
    assert_eq!(make.target, r"C:\usr\bin\make.exe");
    assert!(make.table.is_none());

    let gcc = &cfg.shims["gcc"];
    assert!(matches!(gcc.kind, Kind::Wsl));
    assert_eq!(gcc.target, "gcc");
    assert_eq!(gcc.extra.as_deref(), Some("/mnt"));
}

#[test]
fn write_then_load_round_trips() {
    let src = ShimConfig::load(Path::new("tests/fixtures/shims.toml")).unwrap();
    let out = std::env::temp_dir().join("altshim-test-roundtrip-shims.toml");
    src.write(&out).unwrap();
    let back = ShimConfig::load(&out).unwrap();
    assert_eq!(src, back);
    let _ = std::fs::remove_file(&out);
}

#[test]
fn garbled_config_is_an_error_not_a_panic() {
    let dir = std::env::temp_dir().join("altshim-test-garbled.toml");
    std::fs::write(&dir, "[shims.npm\nkind = ").unwrap();
    assert!(ShimConfig::load(&dir).is_err());
    let _ = std::fs::remove_file(&dir);
}
