//! The modules of the standard library with messages of `.proto` files, which `asterion-proto` has
//! (PRG-74). A person wrote what comes after the line `HAND` in them.

use asterion_proto::Module;
use asterion_spec::library::paths;

use crate::Result;
use crate::files::Repository;

/// The modules.
const MODULES: [&str; 4] = [
    paths::PROTO_KNOWN,
    paths::GRPC_DETAILS,
    paths::GRPC_HEALTH,
    paths::GRPC_REFLECTION,
];

/// The line after which a person wrote the rest.
const HAND: &str = "// From here on, a person wrote this module.\n";

/// The modules with their content.
pub(super) fn modules(repository: &Repository) -> Result<Vec<(String, String)>> {
    let mut made = Vec::new();
    for module in MODULES {
        let path = format!("stdlib/src/{}.ast", module.trim_start_matches("std/"));
        let before = repository.read(&path)?;
        let hand = before.split_once(HAND).map_or("", |(_, hand)| hand);
        let Module { text, .. } =
            asterion_proto::of_library(module).map_err(|problem| problem.to_string())?;
        let whole = format!("{text}\n{HAND}{hand}");
        let formatted = asterion_fmt::format(&whole)
            .map_err(|error| format!("{path} cannot be formatted: {error:?}"))?;
        made.push((path, formatted));
    }
    Ok(made)
}
