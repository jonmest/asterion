//! What an import of a module that is not there most likely means, and two imports of one module.

use asterion_diag::{Edit, Hint, Location, Report};
use asterion_span::{FileId, Symbol};
use asterion_spec::SpecRule;

use crate::modules::elsewhere::{self, Advice, Missing, Place, Role};
use crate::modules::item_tree::Import;
use crate::modules::names::Program;
use crate::modules::suggest;

/// Says which module an import of the file `from` most likely means, if there is none with its
/// path: the one that has all of its names, or one that is called alike.
pub(crate) fn right_module(
    program: Program<'_>,
    from: FileId,
    import: &Import,
    place: Location,
) -> Option<Advice> {
    let names: Vec<_> = import.names.iter().map(|imported| imported.name).collect();
    let with_all = modules_with(program, from, &names);
    let last = |path: &str| path.rsplit('/').next().map(str::to_owned);
    let mut same_name = with_all
        .iter()
        .filter(|path| last(path) == last(&import.path));
    let paths = elsewhere::importable_paths(program, from);
    let similar = suggest::similar(&import.path, paths.into_iter());
    let similar = similar.filter(|path| names.is_empty() || with_all.contains(path));
    let same = same_name.next().cloned();
    let same = same.map(|path| (format!("the module is `{path}`: write"), path));
    let similar = similar.map(|path| (format!("did you mean `{path}`? Write"), path));
    let alike = same.or(similar);
    let only = match &with_all[..] {
        [path] if !names.is_empty() => {
            let names = names.iter().map(|name| program.text(*name));
            let names: Vec<_> = names.map(|name| format!("`{name}`")).collect();
            let are = if names.len() == 1 { "is" } else { "are" };
            let says = format!("{} {are} in `{path}`: write", names.join(", "));
            Some((says, path.clone()))
        }
        _ => None,
    };
    if let Some((says, path)) = alike.or(only) {
        let line = import.written(&path, program.symbols);
        return Some(Advice::Changes(vec![Hint {
            message: format!("{says} `{line}`"),
            edits: vec![Edit::Replace {
                location: place,
                replacement: line,
            }],
        }]));
    }
    // The names are in several modules, or some of them are nowhere.
    let mut hints = Vec::new();
    for imported in &import.names {
        let at = match place {
            Location::Node(anchor) => Location::node(anchor.item, imported.node),
            Location::Text(_) => place,
        };
        let missing = Missing {
            program,
            from,
            name: imported.name,
            imported: Some(at),
            visibility: import.visibility,
        };
        if let Some(Advice::Changes(more)) = missing.advice() {
            hints.extend(more);
        }
    }
    (!hints.is_empty()).then_some(Advice::Changes(hints))
}

/// The modules that the file `from` can import and that declare all of `names`.
fn modules_with(program: Program<'_>, from: FileId, names: &[Symbol]) -> Vec<String> {
    let first = names.first().copied();
    let mut found = Vec::new();
    for (path, file) in elsewhere::usable_modules(program, from) {
        let meant = |name: &Symbol| {
            let missing = Missing::used(program, from, *name);
            let meant = missing.meant_in(file);
            meant.filter(|meant| meant.role == Role::Declared)
        };
        if names.iter().all(|name| meant(name).is_some()) {
            let item = first.and_then(|name| meant(&name)).map(|meant| meant.item);
            found.push(Place {
                item,
                file,
                found: path,
            });
        }
    }
    elsewhere::outermost(program, found)
}

/// The report about two imports of one module, with the one line that says the same.
pub(crate) fn imported_twice(program: &Program<'_>, same: &[&Import], place: Location) -> Report {
    let path = same.first().map_or("", |import| &import.path);
    let binding = same.first().and_then(|import| import.binding);
    let binding = binding.map_or(String::new(), |name| program.text(name));
    let alias = if path.rsplit('/').next() == Some(&binding) {
        String::new()
    } else {
        format!(" as {binding}")
    };
    let mut names: Vec<String> = Vec::new();
    let all = same.iter().flat_map(|import| &import.names);
    for imported in all {
        let name = program.text(imported.name);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let with = if names.is_empty() {
        String::new()
    } else {
        format!(" with {}", names.join(", "))
    };
    let message = format!("`{path}` is imported twice");
    let note = format!(
        "write one line, which gives the name `{binding}` as well: `import {path}{alias}{with}`"
    );
    Report::new(SpecRule::MOD_08, place, message).note(note)
}
