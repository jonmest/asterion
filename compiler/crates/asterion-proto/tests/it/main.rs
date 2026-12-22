//! Code from `.proto` files (PRG-74, PRG-75).

#[cfg(test)]
mod made;
#[cfg(test)]
mod mistakes;

use asterion_proto::{Module, Problem};

/// Makes modules from the first of these files, given as paths and texts.
fn make(files: &[(&str, &str)]) -> Result<Vec<Module>, Problem> {
    let load = |path: &str| {
        let found = files.iter().find(|(known, _)| *known == path);
        found.map(|(_, text)| (*text).to_owned())
    };
    let wanted = files.iter().take(1).map(|(path, _)| (*path).to_owned());
    asterion_proto::make(&wanted.collect::<Vec<_>>(), &load)
}
