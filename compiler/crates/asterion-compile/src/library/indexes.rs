//! What the indexes of the standard library pass on (MOD-33).

use std::collections::BTreeMap;

use asterion_syntax::ast::{AstNode, Import, SourceFile};

use super::files;
use crate::project::path_and_names;

/// The index that passes on a name, by the module that the index has it from, and the name.
pub(super) type PassedOn = BTreeMap<(String, String), &'static str>;

/// What each index of the library passes on.
pub(super) fn all() -> PassedOn {
    let mut found = PassedOn::new();
    for (module, text) in files::library().filter(|(_, text)| is_index(text)) {
        let syntax = asterion_syntax::parse(text).syntax();
        let imports = SourceFile::cast(syntax).into_iter();
        let imports = imports.flat_map(|file| file.imports().collect::<Vec<Import>>());
        for import in imports.filter(|import| import.visibility().is_some()) {
            let (path, names) = path_and_names(&import);
            for name in names {
                found.insert((path.clone(), name), module);
            }
        }
    }
    found
}

/// The module that programs import `name` of the module `own` from.
pub(super) fn place_of(indexes: &PassedOn, own: &'static str, name: &str) -> &'static str {
    let mut place = own;
    // An index has a name from a module below it, so this comes to an end.
    while let Some(index) = indexes.get(&(place.to_owned(), name.to_owned())) {
        place = index;
    }
    place
}

/// The indexes that pass on names of each module, found by the lines of their text.
pub(super) fn of_modules<'text>(
    modules: impl Iterator<Item = (&'static str, &'text str)>,
) -> BTreeMap<&'text str, Vec<&'static str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (module, text) in modules.filter(|(_, text)| is_index(text)) {
        let lines = text.lines().filter(|line| line.starts_with("pub"));
        for line in lines {
            let mut words = line.split_whitespace().skip(1);
            if words.next() == Some("import")
                && let Some(path) = words.next()
            {
                found.entry(path).or_default().push(module);
            }
        }
    }
    found
}

fn is_index(text: &str) -> bool {
    text.contains("\npub import ") || text.contains("\npub(pkg) import ")
}
