//! Changes the version that `asterion.toml` files ask for, and nothing else in them (PKG-15).

use std::io::{self, ErrorKind};
use std::ops::Range;
use std::path::{Path, PathBuf};

use toml::de::DeTable;

use crate::disk;
use crate::packages::manifest::FILE;
use crate::packages::version::Requirement;

/// The new text of an `asterion.toml`.
pub(crate) struct Edit {
    pub(crate) file: PathBuf,
    pub(crate) text: String,
}

/// Changes the version of the dependency `name` in the text of each file in `edits`. Whether one
/// of them asks for it by version.
pub(crate) fn raise(edits: &mut [Edit], name: &str, version: &Requirement) -> bool {
    let mut is_asked = false;
    for edit in edits {
        for place in versions_of(&edit.text, name).into_iter().rev() {
            // A version has only letters, digits, `.`, and `-`, so it needs no `\`.
            edit.text.replace_range(place, &format!("\"{version}\""));
            is_asked = true;
        }
    }
    is_asked
}

/// The `asterion.toml` files of these packages, as they are.
pub(crate) fn read(programs: &[PathBuf]) -> io::Result<Vec<Edit>> {
    let read = |program: &PathBuf| {
        let file = program.join(FILE);
        let text = match disk::read(&file) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            // A single file is a program too.
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                String::new()
            }
            Err(error) => return Err(error),
        };
        Ok(Edit { file, text })
    };
    programs.iter().map(read).collect()
}

/// Writes the files whose text changed.
pub(crate) fn write(edits: &[Edit]) -> io::Result<()> {
    for Edit { file, text } in edits {
        let is_changed = |before: Vec<u8>| before != text.as_bytes();
        if disk::read(file).is_ok_and(is_changed) {
            disk::replace(Path::new(file), text)?;
        }
    }
    Ok(())
}

/// Where the text has the versions of the dependency `name`, with their quotes, from the first to
/// the last. None if the text is not TOML, which is reported where the packages are read.
fn versions_of(text: &str, name: &str) -> Vec<Range<usize>> {
    let Ok(file) = DeTable::parse(text) else {
        return Vec::new();
    };
    let sections = ["dependencies", "dev_dependencies"];
    let places = sections.iter().filter_map(|section| {
        let dependency = file.get_ref().get(*section)?.get_ref().get(name)?;
        Some(dependency.get_ref().get("version")?.span())
    });
    let mut places: Vec<_> = places.collect();
    places.sort_by_key(|place| place.start);
    places
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{Edit, raise};
    use crate::packages::version::Requirement;

    // [PKG-15]
    #[test]
    fn only_the_version_of_the_dependency_changes() {
        let raised = |text: &str| {
            let mut edits = [Edit {
                file: PathBuf::from("asterion.toml"),
                text: text.to_owned(),
            }];
            let version = Requirement::parse("2.0").unwrap();
            let is_asked = raise(&mut edits, "json", &version);
            is_asked.then(|| edits[0].text.clone())
        };
        let text = "[package] # version = \"1\"\nname = \"shop\"\nversion = \"1.4.0\"\n\n\
                    [dependencies]\nxml = { git = \"json\", version = \"1.4\" }\n\
                    json = { git = \"x\",  version=  \"1.4\" } # json\n";
        assert_eq!(
            raised(text),
            Some(text.replace("version=  \"1.4\"", "version=  \"2.0\""))
        );
        let table = "[dev_dependencies.json]\ngit = 'x'\nversion = '1.4'\n";
        assert_eq!(raised(table), Some(table.replace("'1.4'", "\"2.0\"")));
        assert_eq!(
            raised("[dependencies]\njson = { path = \"../json\" }\n"),
            None
        );
    }
}
