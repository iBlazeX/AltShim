use altshim_common::{load_mappings, Mapping};
use std::collections::BTreeMap;
use std::path::PathBuf;

// ~/.altshim — user overrides and config live here (spec §9), independent of
// the LOCALAPPDATA shim home. ALTSHIM_USER_HOME redirects the HOME for tests.
pub fn user_altshim_dir() -> PathBuf {
    let home = std::env::var_os("ALTSHIM_USER_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(PathBuf::from)
        })
        .unwrap_or_else(|| PathBuf::from("."));
    home.join(".altshim")
}

// Shipped tables (embedded at build time) merged with user overrides — a user
// file fully replaces the shipped pair (design §4).
pub fn load_tables() -> BTreeMap<(String, String), Mapping> {
    let mut t = crate::embedded_tables::shipped();
    let overrides = user_altshim_dir().join("overrides");
    if let Ok(o) = load_mappings(Path::new("/nonexistent"), &overrides) {
        for (k, v) in o {
            t.insert(k, v);
        }
    }
    t
}

#[derive(serde::Deserialize, Default)]
pub struct PinFile {
    #[serde(default)]
    pub route: BTreeMap<String, String>,
    #[serde(default)]
    pub strict: bool,
}

// ~/.altshim/config.toml: route = { npm = "bun" }, strict = true.
pub fn read_pins() -> PinFile {
    let text = std::fs::read_to_string(user_altshim_dir().join("config.toml")).unwrap_or_default();
    toml::from_str(&text).unwrap_or_default()
}

use std::path::Path;
