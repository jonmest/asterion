//! The modules of the standard library with messages of `.proto` files, which `asterion-proto` has
//! (PRG-74).

use asterion_proto::Module;

use crate::Result;

/// The modules with their content.
pub(super) fn modules() -> Result<Vec<(String, String)>> {
    let mut made = Vec::new();
    for module in asterion_proto::LIBRARY_MODULES {
        let path = format!("stdlib/src/{}.ast", module.trim_start_matches("std/"));
        let Module { text, .. } =
            asterion_proto::of_library(module).map_err(|problem| problem.to_string())?;
        let formatted = asterion_fmt::format(&text)
            .map_err(|error| format!("{path} cannot be formatted: {error:?}"))?;
        made.push((path, formatted));
    }
    Ok(made)
}
