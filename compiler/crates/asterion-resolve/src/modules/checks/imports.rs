//! What an import of a module that is not there most likely means, and two imports of one module.

use asterion_diag::{Edit, Hint, Location, Report};
use asterion_span::{FileId, Symbol};
use asterion_spec::SpecRule;

use crate::modules::elsewhere::{self, Advice, Missing, Place, Role};
use crate::modules::item_tree::{Import, ImportedName, Visibility};
use crate::modules::names::Program;
use crate::modules::other_names::Parts;
use crate::modules::suggest;

/// How the paths of the standard library begin.
const LIBRARY: &str = "std/";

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
    let same_word = with_same_word(program, from, import, place);
    let with_some = same_word
        .iter()
        .filter(|(with, _)| *with == With::SomeNames);
    let with_some: Vec<_> = with_some.map(|(_, hint)| hint.clone()).collect();
    if !with_some.is_empty() {
        return Some(Advice::Changes(with_some));
    }
    let mut hints = for_each_name(program, from, import, place);
    if hints.is_empty() {
        hints.extend(same_word.into_iter().map(|(_, hint)| hint));
    }
    if hints.is_empty() {
        return names.iter().find_map(|name| {
            let missing = Missing::used(program, from, *name);
            let known = missing.other_name_of_known(Parts::LeftOut);
            known.or_else(|| missing.other_name())
        });
    }
    (!hints.is_empty()).then_some(Advice::Changes(hints))
}

/// The imports of the names, which are in several modules, and some of them nowhere.
fn for_each_name(
    program: Program<'_>,
    from: FileId,
    import: &Import,
    place: Location,
) -> Vec<Hint> {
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
            called: None,
            imported: Some(at),
            visibility: import.visibility,
        };
        if let Some(Advice::Changes(more)) = missing.advice() {
            hints.extend(more);
        }
    }
    hints
}

/// What a module has of an import that it does not have all names of.
#[derive(Clone, Copy, PartialEq, Eq)]
enum With {
    SomeNames,
    None,
}

/// The modules of the library with the last word of the import, which do not have all of its names
/// (MOD-42).
fn with_same_word(
    program: Program<'_>,
    from: FileId,
    import: &Import,
    place: Location,
) -> Vec<(With, Hint)> {
    let in_library = |path: &str| path.starts_with(LIBRARY);
    let last = |path: &str| path.rsplit('/').next().map(str::to_owned);
    let mut modules = elsewhere::usable_modules(program, from);
    modules.retain(|(path, _)| {
        in_library(path) && in_library(&import.path) && last(path) == last(&import.path)
    });
    let hints = modules.iter().map(|(path, file)| {
        let is_there = |name: &ImportedName| {
            let meant = Missing::used(program, from, name.name).meant_in(*file);
            meant.is_some_and(|meant| meant.role == Role::Declared)
        };
        let (names, others): (Vec<_>, Vec<_>) = import.names.iter().copied().partition(is_there);
        let others = others.iter().map(|name| program.text(name.name));
        let others = suggest::either(&others.collect::<Vec<_>>());
        let with = if names.is_empty() {
            With::None
        } else {
            With::SomeNames
        };
        let line = Import {
            names,
            ..import.clone()
        };
        let line = line.written(path, program.symbols);
        let hint = Hint {
            message: format!("the module is `{path}`, which has no {others}: write `{line}`"),
            edits: vec![Edit::Replace {
                location: place,
                replacement: line,
            }],
        };
        (with, hint)
    });
    hints.collect()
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
    let names = in_parentheses(&names);
    let message = format!("`{path}` is imported twice");
    let note = format!(
        "write one import, which also gives the module the name `{binding}`: `import \
         {path}{names}{alias}`"
    );
    Report::new(SpecRule::MOD_08, place, message).note(note)
}

/// The names of an import after its path: ` (Order, confirm)`, or nothing without a name.
pub(crate) fn in_parentheses(names: &[String]) -> String {
    if names.is_empty() {
        String::new()
    } else {
        format!(" ({})", names.join(", "))
    }
}

/// The start of an import of `path` that passes its names on to `visibility`.
pub(crate) fn head(visibility: Visibility, path: &str) -> String {
    let word = match visibility {
        Visibility::Private => "",
        Visibility::Package => "pub(pkg) ",
        Visibility::Public => "pub ",
    };
    format!("{word}import {path}")
}
