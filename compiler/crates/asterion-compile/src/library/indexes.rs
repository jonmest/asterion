//! What the indexes of the standard library pass on (MOD-33).

use std::collections::BTreeMap;

use asterion_span::SymbolTable;

use crate::files::File;

/// A name of a module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct NameOf {
    module: String,
    name: String,
}

/// The index that passes on each name, by the module that the index has it from.
pub(super) type PassedOn = BTreeMap<NameOf, String>;

/// What each index among `modules` passes on.
pub(super) fn all<'library>(
    modules: impl Iterator<Item = &'library File>,
    symbols: &SymbolTable,
) -> PassedOn {
    let mut found = PassedOn::new();
    for module in modules {
        let imports = module.tree.imports.iter();
        let passing = imports.filter(|import| import.passes_on());
        for import in passing {
            for imported in &import.names {
                let name = NameOf {
                    module: import.path.clone(),
                    name: symbols.text(imported.name),
                };
                found.insert(name, module.module.clone());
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
