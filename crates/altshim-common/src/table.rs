use crate::CommonError;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mapping {
    pub from: String,
    pub to_command: String,
    pub to_prefix: Option<String>,
    pub verbs: BTreeMap<String, String>,
    pub no_equivalent: Vec<String>,
    pub divergence_notices: Vec<String>,
    // The table's own TOML text: the CLI embeds it into shims.toml entries so
    // the stub stays self-contained (design §2).
    pub raw: String,
}

// TOML file shape (design §4): [from] name, [to] command/prefix,
// [no-equivalent] verbs, [divergence-notices] notes.
#[derive(Deserialize)]
struct RawMapping {
    from: RawFrom,
    to: RawTo,
    verbs: BTreeMap<String, String>,
    #[serde(rename = "no-equivalent", default)]
    no_equivalent: RawVerbs,
    #[serde(rename = "divergence-notices", default)]
    divergence_notices: RawNotes,
}

#[derive(Deserialize)]
struct RawFrom {
    name: String,
}

#[derive(Deserialize)]
struct RawTo {
    command: String,
    #[serde(default)]
    prefix: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawVerbs {
    #[serde(default)]
    verbs: Vec<String>,
}

#[derive(Deserialize, Default)]
struct RawNotes {
    #[serde(default)]
    notes: Vec<String>,
}

impl Mapping {
    pub fn parse(toml_str: &str) -> Result<Mapping, CommonError> {
        let raw: RawMapping = toml::from_str(toml_str)
            .map_err(|e| CommonError::Parse(format!("invalid mapping table: {e}")))?;
        for (verb, to) in &raw.verbs {
            if to.trim().is_empty() {
                return Err(CommonError::Parse(format!(
                    "verb '{verb}' maps to empty string (from {} → {})",
                    raw.from.name, raw.to.command
                )));
            }
        }
        if raw.verbs.is_empty() && raw.no_equivalent.verbs.is_empty() {
            return Err(CommonError::Parse(format!(
                "mapping {} → {} has no verbs table",
                raw.from.name, raw.to.command
            )));
        }
        Ok(Mapping {
            from: raw.from.name,
            to_command: raw.to.command,
            to_prefix: raw.to.prefix,
            verbs: raw.verbs,
            no_equivalent: raw.no_equivalent.verbs,
            divergence_notices: raw.divergence_notices.notes,
            raw: toml_str.to_string(),
        })
    }
}

// Files live at <dir>/<from>/<target>.toml; keyed by (from, target).
// A user file fully replaces the shipped pair file.
pub fn load_mappings(
    shipped_dir: &Path,
    overrides_dir: &Path,
) -> Result<BTreeMap<(String, String), Mapping>, CommonError> {
    let mut maps = BTreeMap::new();
    collect_dir(shipped_dir, &mut maps)?;
    collect_dir(overrides_dir, &mut maps)?; // user wins: overwrites the pair entry
    Ok(maps)
}

fn collect_dir(
    dir: &Path,
    maps: &mut BTreeMap<(String, String), Mapping>,
) -> Result<(), CommonError> {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        // Missing overrides dir is normal; anything else is a real error.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(CommonError::Io(e)),
    };
    for from_dir in entries {
        let from_dir = from_dir.map_err(CommonError::Io)?;
        let from_name = from_dir.file_name().to_string_lossy().into_owned();
        for pair in std::fs::read_dir(from_dir.path()).map_err(CommonError::Io)? {
            let pair = pair.map_err(CommonError::Io)?;
            let fname = pair.file_name().to_string_lossy().into_owned();
            if !fname.ends_with(".toml") {
                continue;
            }
            let target = fname.trim_end_matches(".toml").to_string();
            let text = std::fs::read_to_string(pair.path()).map_err(CommonError::Io)?;
            let m = Mapping::parse(&text).map_err(|e| CommonError::Parse(e.to_string()))?;
            maps.insert((from_name.clone(), target), m);
        }
    }
    Ok(())
}
