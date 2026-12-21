//! The line of `[dependencies]` that would let a package import another package of the program
//! (PKG-06).

use std::path::{Component, Path};

use asterion_compile::Offer;

use crate::packages::manifest::Source;
use crate::packages::search::Found;

/// The lines that each package could add, in the order of `found`.
pub(crate) fn all(found: &[Found]) -> Vec<Vec<Offer>> {
    (0..found.len()).map(|index| of(found, index)).collect()
}

/// The lines that the package at `index` could add, one for each other package that has a name
/// and a known place, and that it does not depend on yet.
fn of(found: &[Found], index: usize) -> Vec<Offer> {
    let Some(importer) = found.get(index) else {
        return Vec::new();
    };
    let is_listed = |other: usize| {
        let mut dependencies = importer.dependencies.iter();
        dependencies.any(|dependency| dependency.package == other)
    };
    let mut offers = Vec::new();
    for (other, package) in found.iter().enumerate().skip(1) {
        let (Some(name), Some(source)) = (&package.name, &package.source) else {
            continue;
        };
        if other == index || is_listed(other) {
            continue;
        }
        let entry = match source {
            Source::Path(_) => format!(
                "{name} = {{ path = \"{}\" }}",
                relative(&importer.full, &package.full)
            ),
            Source::Git(commit) => {
                let folder = commit.folder.as_ref();
                let folder = folder.map_or_else(String::new, |path| format!(", path = \"{path}\""));
                format!(
                    "{name} = {{ git = \"{}\", commit = \"{}\"{folder} }}",
                    commit.url, commit.id
                )
            }
            Source::Version(wanted) => {
                let folder = wanted.folder.as_ref();
                let folder = folder.map_or_else(String::new, |path| format!(", path = \"{path}\""));
                format!(
                    "{name} = {{ git = \"{}\", version = \"{}\"{folder} }}",
                    wanted.url, wanted.version
                )
            }
        };
        offers.push(Offer {
            name: name.clone(),
            entry,
        });
    }
    offers
}

/// The path from the folder `from` to the folder `to`, with `/` between its parts. Both are full
/// paths.
fn relative(from: &Path, to: &Path) -> String {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = from.len().saturating_sub(shared);
    let mut parts = vec![String::from(".."); up];
    for part in to.iter().skip(shared) {
        if let Component::Normal(name) = part {
            parts.push(name.to_string_lossy().into_owned());
        }
    }
    if parts.is_empty() {
        return String::from(".");
    }
    parts.join("/")
}
