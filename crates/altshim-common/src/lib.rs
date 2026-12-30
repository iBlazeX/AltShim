use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Forward,
    Mapped,
    Wsl,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShimEntry {
    pub kind: Kind,
    pub target: String,
    pub domain: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra: Option<String>,
    // strict = true disables the unmapped-verb PATH fallthrough (spec §6).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strict: Option<bool>,
    // v0.2: crate semver stamped at apply() time; entries without it (v0.1.0)
    // are stale until the first new `scan --apply` refreshes them.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ShimConfig {
    #[serde(default)]
    pub shims: BTreeMap<String, ShimEntry>,
}

#[derive(Debug)]
pub enum CommonError {
    Io(std::io::Error),
    Parse(String),
}

impl fmt::Display for CommonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CommonError::Io(e) => write!(f, "io error: {e}"),
            CommonError::Parse(msg) => write!(f, "parse error: {msg}"),
        }
    }
}

impl std::error::Error for CommonError {}

impl ShimConfig {
    pub fn load(path: &Path) -> Result<ShimConfig, CommonError> {
        let text = std::fs::read_to_string(path).map_err(CommonError::Io)?;
        toml::from_str(&text).map_err(|e| CommonError::Parse(e.to_string()))
    }

    pub fn write(&self, path: &Path) -> Result<(), CommonError> {
        let text =
            toml::to_string_pretty(self).map_err(|e| CommonError::Parse(e.to_string()))?;
        // Atomic-ish replace: write a sibling temp file, then rename over the
        // target so a crash never leaves a garbled shims.toml (every stub
        // invocation reads it).
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, text).map_err(CommonError::Io)?;
        if path.exists() {
            std::fs::remove_file(path).map_err(CommonError::Io)?;
        }
        std::fs::rename(&tmp, path).map_err(CommonError::Io)
    }
}

pub mod table;

pub use table::{load_mappings, Mapping};

pub fn crate_identity() -> &'static str {
    env!("CARGO_PKG_NAME")
}

#[cfg(test)]
mod tests {
    #[test]
    fn identity_is_present() {
        assert_eq!(super::crate_identity(), "altshim-common");
    }
}
