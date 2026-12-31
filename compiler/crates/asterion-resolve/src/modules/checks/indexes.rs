//! What is wrong with an import that passes on names, and with one of a module that has nothing for
//! others (MOD-33, MOD-34).

use asterion_diag::{Edit, Hint, Location, Report};
use asterion_span::{FileId, SymbolTable, UnorderedSet};
use asterion_spec::SpecRule;

use crate::modules::item_tree::{Import, ImportedName, Item, ItemKind, Visibility};
use crate::modules::names::Program;
use crate::modules::passed_on::Given;

/// What is wrong with an import that passes on names, as it is written: it names nothing, as in
/// `pub import yaml/parser`, or gives the module a name.
pub(crate) fn wrong_form(
    import: &Import,
    place: Location,
    symbols: &SymbolTable,
) -> Option<Report> {
    if !import.passes_on() {
        return None;
    }
    let path = &import.path;
    if import.names.is_empty() {
        let message =
            "`pub import` needs names in parentheses, which other modules then import from here";
        let report = Report::new(SpecRule::MOD_33, place, message);
        return Some(
            report
                .note(format!(
                    "write `{} (...)` with the names that others get from this module",
                    import.head(path)
                ))
                .note(format!(
                    "`pub import` cannot export a whole module; others import it with `import \
                     {path}`"
                )),
        );
    }
    import.binding.map(|_| {
        let message = "`pub import` cannot have `as`";
        let names = Import {
            binding: None,
            ..import.clone()
        };
        let line = names.written(path, symbols);
        Report::new(SpecRule::MOD_33, place, message).hint(Hint {
            message: format!("write `{line}`, and `import {path}` as well to use the module here"),
            edits: vec![Edit::Replace {
                location: place,
                replacement: line,
            }],
        })
    })
}

/// What is wrong with passing on the name `imported`, which stands for `given`.
pub(crate) fn problem(
    program: &Program<'_>,
    index: FileId,
    imported: ImportedName,
    given: &Given<'_>,
) -> Option<Report> {
    let modules = program.modules;
    let place = Location::node((program.trees)(index).imports_id, imported.node);
    let name = program.text(imported.name);
    let path = modules.path_of(given.module).unwrap_or_default();
    if modules.package_of(given.module) != modules.package_of(index) {
        let message = format!(
            "`{name}` is from another package, so it cannot be exported here with `pub import`"
        );
        let report = Report::new(SpecRule::MOD_34, place, message);
        return Some(report.note(format!(
            "others write `import {path} ({name})`; to use it here, import it without `pub`"
        )));
    }
    if given.visibility == Visibility::Public {
        return Some(public_already(program, given, place));
    }
    let ways = modules.ways(given.item.id).iter();
    let mut same = ways.filter(|way| way.from == given.module);
    let first = same.next().filter(|first| first.index != index)?;
    let other = modules.path_of(first.index).unwrap_or_default();
    let own = modules.path_of(index).unwrap_or_default();
    let message = format!("`{name}` is exported from `{other}` and from `{own}`");
    let there = Location::node((program.trees)(first.index).imports_id, first.node);
    Some(
        Report::new(SpecRule::MOD_34, place, message)
            .label(there, format!("`{other}` exports it here"))
            .note(format!(
                "keep only one of the two `pub import`, or write `pub(pkg) import` in `{other}`"
            )),
    )
}

/// The report about passing on something that others can import from its own module.
fn public_already(program: &Program<'_>, given: &Given<'_>, place: Location) -> Report {
    let item = given.item;
    let name = program.text(item.id.name);
    let path = program.modules.path_of(given.module).unwrap_or_default();
    let message = format!("`{name}` is already exported from `{path}`, so leave it out here");
    let report = Report::new(SpecRule::MOD_34, place, message);
    if item.id.file != given.module {
        return report.note(format!(
            "or keep it here, and write `pub(pkg) import` in `{path}`"
        ));
    }
    let declared = Location::node(item.id, item.name);
    report
        .label(declared, "declared here with `pub`")
        .note(format!(
            "or keep it here, and write `pub(pkg)` before `{name}` in `{path}`"
        ))
}

/// The report about the import of a module of another package that has nothing for others.
pub(crate) fn nothing_for_others(
    program: &Program<'_>,
    from: FileId,
    import: &Import,
    file: FileId,
    place: Location,
) -> Report {
    let modules = program.modules;
    let mut own = (program.trees)(file).items.iter();
    let has_functions = own.any(|item| item.visibility == Visibility::Public);
    if let Some(index) = program.index_of(file)
        && (has_functions || modules.prelude() == Some(index))
    {
        return part_of_index(program, from, import, Part { file, index }, place);
    }
    let path = &import.path;
    let message = format!("`{path}` has nothing for other packages");
    let report = Report::new(SpecRule::MOD_34, place, message);
    let items = (program.trees)(file).items.iter();
    let passed_on = items.filter(|item| {
        let is_wanted = import.names.iter().any(|name| name.name == item.id.name);
        (import.names.is_empty() || is_wanted) && item.has_own_name()
    });
    let mut passed_on = passed_on.filter(|item| item.audience(modules) == Visibility::Public);
    let index = passed_on.next().map(|item| modules.place_of(item.id));
    let Some(index) = index else {
        return if modules.is_in_library(file) {
            report
        } else {
            report.note("only declarations with `pub` before them can be used by other packages")
        };
    };
    // An example says the name of its own package, as other packages do.
    let index = modules.path_from(from, index).unwrap_or_default();
    let line = import.written(&index, program.symbols);
    report.hint(Hint {
        message: format!("import it from `{index}`: write `{line}`"),
        edits: vec![Edit::Replace {
            location: place,
            replacement: line,
        }],
    })
}

/// A module that is a part of an index.
#[derive(Clone, Copy)]
struct Part {
    file: FileId,
    index: FileId,
}

/// The report about the import of a part of an index by another package.
// [MOD-40]
fn part_of_index(
    program: &Program<'_>,
    from: FileId,
    import: &Import,
    Part { file, index }: Part,
    place: Location,
) -> Report {
    let modules = program.modules;
    let path = &import.path;
    let report = |message| Report::new(SpecRule::MOD_40, place, message);
    // The prelude is the index that has no path.
    let Some(index_path) = modules.path_from(from, index) else {
        let hint = Hint {
            message: "leave out this import: its names can be used everywhere without one"
                .to_owned(),
            edits: vec![Edit::Replace {
                location: place,
                replacement: String::new(),
            }],
        };
        return report(format!("`{path}` is a part of the prelude")).hint(hint);
    };
    let is_there = |name: &ImportedName| program.given(index, name.name).is_some();
    let (names, others): (Vec<_>, Vec<_>) = import.names.iter().copied().partition(is_there);
    let mut report = report(format!(
        "`{path}` can be imported only in its own package; other packages import from \
         `{index_path}`"
    ));
    // Functions of types alone need no import.
    if !names.is_empty() || others.is_empty() {
        let line = Import {
            names,
            ..import.clone()
        };
        let line = line.written(&index_path, program.symbols);
        report = report.hint(Hint {
            message: format!("write `{line}`"),
            edits: vec![Edit::Replace {
                location: place,
                replacement: line,
            }],
        });
    }
    for name in others {
        let item = (program.trees)(file).named(name.name);
        let is_function = item.is_some_and(|item| item.kind == ItemKind::Function);
        let name = program.text(name.name);
        report = report.note(if is_function {
            by_the_dot(&name)
        } else {
            format!("`{index_path}` does not export `{name}`, so other packages cannot use it")
        });
    }
    report
}

/// How a function of a type is called that its module does not give to others by name. A type or an
/// effect that a module of the core has is known everywhere.
pub(crate) fn by_the_dot(name: &str) -> String {
    if name.starts_with(char::is_uppercase) {
        return format!("`{name}` needs no import: it can be used everywhere");
    }
    format!(
        "`{name}` needs no import: it is called on a value, as in `value.{name}(...)`, or on its \
         type, as in `Type.{name}(...)`"
    )
}

/// The report about a name that others get from an index, and not from the module that declares it.
pub(crate) fn from_index(
    program: &Program<'_>,
    from: FileId,
    item: &Item,
    name: &str,
    place: Location,
) -> Option<Report> {
    let modules = program.modules;
    if !item.visible_to(from, modules) {
        return None;
    }
    let index = modules.path_from(from, modules.place_of(item.id))?;
    let message = format!("`{name}` is imported from `{index}`, and not from its own module");
    let line = format!("import {index} ({name})");
    let edits = vec![
        Edit::DropImported(place),
        Edit::Import {
            file: from,
            path: index,
            name: Some(name.to_owned()),
        },
    ];
    Some(Report::new(SpecRule::MOD_34, place, message).hint(Hint {
        message: format!("write `{line}`"),
        edits,
    }))
}

/// What the imports of an index say instead, if a part of it imports the index: the modules that
/// have the names.
pub(crate) fn imports_of_parts(
    program: &Program<'_>,
    index: FileId,
    import: &Import,
) -> Vec<String> {
    let modules = program.modules;
    let mut lines: Vec<(String, Vec<String>)> = Vec::new();
    for imported in &import.names {
        let passed = program.given(index, imported.name);
        let Some(given) = passed.filter(|given| given.item.id.file != index) else {
            continue;
        };
        let path = modules.path_of(given.item.id.file).unwrap_or_default();
        let name = program.text(imported.name);
        match lines.iter_mut().find(|(other, _)| *other == path) {
            Some((_, names)) => names.push(name),
            None => lines.push((path, vec![name])),
        }
    }
    let lines = lines.into_iter();
    lines
        .map(|(path, names)| format!("`import {path} ({})`", names.join(", ")))
        .collect()
}

/// Whether the imports of `start` lead to `goal`.
pub(crate) fn leads_to(program: &Program<'_>, start: FileId, goal: FileId) -> bool {
    let mut seen = UnorderedSet::default();
    let mut left = vec![start];
    while let Some(file) = left.pop() {
        if file == goal {
            return true;
        }
        if !seen.insert(file) {
            continue;
        }
        let imports = (program.trees)(file).imports.iter();
        left.extend(imports.filter_map(|import| program.modules.find_from(file, &import.path)));
    }
    false
}
