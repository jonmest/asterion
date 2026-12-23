//! What the indexes of the standard library pass on (MOD-33).

use std::collections::BTreeMap;

use asterion_syntax::ast::{AstNode, Import, SourceFile};

use crate::project::editor::tokens;

/// A name of a module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NameOf {
    module: String,
    name: String,
}

/// The index that passes on each name, by the module that the index has it from.
pub(super) type PassedOn = BTreeMap<NameOf, String>;

/// What each index among `modules` passes on, each with its text.
pub(super) fn all<'text>(modules: impl Iterator<Item = (&'text str, &'text str)>) -> PassedOn {
    let mut found = PassedOn::new();
    let indexes = modules.filter(|(_, text)| is_index(text));
    for (module, text) in indexes {
        let syntax = asterion_syntax::parse(text).syntax();
        let imports = SourceFile::cast(syntax).into_iter();
        let imports = imports.flat_map(|file| file.imports().collect::<Vec<Import>>());
        let passing = imports.filter(|import| import.visibility().is_some());
        for import in passing {
            let (path, names) = tokens::path_and_names(&import);
            for name in names {
                let from = path.clone();
                found.insert(NameOf { module: from, name }, module.to_owned());
            }
        }
    }
    found
}

/// The module that programs import `name` of the module `own` from.
pub(super) fn place_of<'path>(indexes: &'path PassedOn, own: &'path str, name: &str) -> &'path str {
    let mut place = own;
    // An index has a name from a module below it, so this comes to an end.
    loop {
        let next = NameOf {
            module: place.to_owned(),
            name: name.to_owned(),
        };
        let Some(index) = indexes.get(&next) else {
            return place;
        };
        place = index;
    }
}

/// The indexes that pass on names of each module, found by the lines of their text.
pub(super) fn of_modules<'text>(
    modules: impl Iterator<Item = (&'static str, &'text str)>,
) -> BTreeMap<&'text str, Vec<&'static str>> {
    let mut found: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let modules = modules.filter(|(_, text)| is_index(text));
    for (module, text) in modules {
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
