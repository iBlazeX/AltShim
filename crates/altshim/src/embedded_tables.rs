use altshim_common::Mapping;
use std::collections::BTreeMap;

// Shipped mapping tables, embedded at build time (design §2/§4).
pub fn shipped() -> BTreeMap<(String, String), Mapping> {
    let mut m = BTreeMap::new();
    macro_rules! add {
        ($from:literal, $target:literal) => {
            m.insert(
                ($from.to_string(), $target.to_string()),
                Mapping::parse(include_str!(concat!(
                    "../../../mappings/",
                    $from,
                    "/",
                    $target,
                    ".toml"
                )))
                .expect("shipped table parses"),
            );
        };
    }
    add!("npm", "bun");
    add!("npm", "pnpm");
    add!("npm", "yarn");
    add!("npm", "npm");
    add!("pnpm", "bun");
    add!("pnpm", "npm");
    add!("pnpm", "yarn");
    add!("pnpm", "pnpm");
    add!("yarn", "bun");
    add!("yarn", "npm");
    add!("yarn", "pnpm");
    add!("yarn", "yarn");
    add!("pip", "uv");
    add!("virtualenv", "uv");
    add!("venv", "uv");
    m
}
