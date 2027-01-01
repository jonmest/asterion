//! Where the names of earlier versions of the standard library are now (MOD-42).

use asterion_diag::{Edit, Hint, Location};
use asterion_spec::library::{self, paths};

use crate::modules::checks::indexes;
use crate::modules::elsewhere::Advice;
use crate::modules::item_tree::Import;
use crate::modules::names::{Primitive, Program};

/// Where a name of an earlier version is now.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Moved<'table> {
    /// The module and the name there. `None` if it is gone.
    to: Option<Place<'table>>,
    /// What a person has to know.
    why: &'table str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place<'table> {
    module: &'table str,
    name: &'table str,
}

/// What an import that has to change needs in one module.
struct Needed<'table> {
    module: &'table str,
    /// The names, each as it was and as it is.
    names: Vec<(String, &'table str)>,
}

/// The lines of the table about the module `path`: what stands before the arrow after the path, the
/// place after it, and the text after `#`.
fn lines<'table>(
    table: &'table str,
    path: &str,
) -> impl Iterator<Item = (&'table str, &'table str, &'table str)> {
    let last = path.rsplit('/').next().and_then(Primitive::named);
    let is_whole = last.is_some_and(|ty| ty.integer_range().is_some());
    // One line is for all types of whole numbers.
    let path = if is_whole { "std/INT" } else { path };
    let start = format!("{path}.");
    table.lines().filter_map(move |line| {
        let (line, why) = line.split_once(" #").unwrap_or((line, ""));
        let (from, to) = line
            .split_once(" -> ")
            .or_else(|| line.split_once(" !> "))?;
        Some((from.strip_prefix(&start)?, to.trim(), why.trim()))
    })
}

/// Looks for a name of a module in the table. Only a line for the name itself counts, and not one
/// for something in it, such as an operation of an effect.
fn find<'table>(table: &'table str, path: &str, name: &str) -> Option<Moved<'table>> {
    lines(table, path).find_map(|(from, to, why)| {
        let several = from
            .strip_prefix('{')
            .and_then(|from| from.strip_suffix('}'));
        let known = match several {
            Some(names) => names.split(' ').find(|known| *known == name)?,
            None if from == name || from == "*" => from,
            None => return None,
        };
        let to = match to.rsplit_once('.') {
            Some((module, "*")) => Some(Place {
                module,
                name: known,
            }),
            Some((module, name)) => Some(Place { module, name }),
            None => None,
        };
        Some(Moved { to, why })
    })
}

/// Whether every module knows what is in a module of the library, because the prelude passes it on.
fn needs_no_import(program: Program<'_>, module: &str) -> bool {
    let of_prelude = program.modules.find_in_library(module).is_some_and(|file| {
        let index = program.index_of(file);
        index.is_some() && index == program.modules.prelude()
    });
    of_prelude || module == paths::CORE
}

/// The modules that have the names of the module `path` now. The one with the same last word comes
/// first, and then the one with the most names.
fn modules_of<'table>(table: &'table str, path: &str) -> Vec<&'table str> {
    let mut found: Vec<(usize, &str)> = Vec::new();
    let own = lines(table, path).filter(|(from, _, _)| !from.contains('.'));
    for (from, to, _) in own {
        let Some((module, _)) = to.rsplit_once('.') else {
            continue;
        };
        let count = from.split(' ').count();
        match found.iter_mut().find(|(_, known)| *known == module) {
            Some((sum, _)) => *sum += count,
            None => found.push((count, module)),
        }
    }
    let last = |path: &str| path.rsplit('/').next().unwrap_or_default().to_owned();
    let is_same = |module: &str| last(module) == last(path);
    found.sort_by_key(|(count, module)| (!is_same(module), usize::MAX - count));
    found.into_iter().map(|(_, module)| module).collect()
}

/// What to write instead of an import of a module of an earlier version, or of names that such a
/// module had.
pub(crate) fn advice(program: Program<'_>, import: &Import, place: Location) -> Vec<Advice> {
    if import.names.is_empty() {
        let modules = modules_of(library::MOVED, &import.path);
        let mut modules = modules.into_iter();
        let module = modules.find(|module| {
            *module == paths::CORE || program.modules.find_in_library(module).is_some()
        });
        if module.is_some_and(|module| needs_no_import(program, module)) {
            let note = "its names need no import any more: leave the import out";
            return vec![Advice::Note(note.to_owned())];
        }
        let advice = module.map(|module| {
            let line = import.written(module, program.symbols);
            replaced(place, format!("it is `{module}` now: write `{line}`"), line)
        });
        let whole = || removed(&import.path, "*", &import.path);
        return advice.or_else(whole).into_iter().collect();
    }
    let mut needed: Vec<Needed<'_>> = Vec::new();
    let mut advice = Vec::new();
    for imported in &import.names {
        let old = program.text(imported.name);
        let Some(Moved { to, why }) = find(library::MOVED, &import.path, &old) else {
            continue;
        };
        let Some(to) = to else {
            advice.push(Advice::Note(gone(&old, why)));
            continue;
        };
        advice.extend(without_import(program, to, why).map(Advice::Note));
        if !can_be_imported(program, to) {
            continue;
        }
        match needed.iter_mut().find(|known| known.module == to.module) {
            Some(known) => known.names.push((old, to.name)),
            None => needed.push(Needed {
                module: to.module,
                names: vec![(old, to.name)],
            }),
        }
    }
    if !needed.is_empty() {
        advice.push(replaced(
            place,
            sentence(&needed),
            lines_of(&needed).join("\n"),
        ));
    }
    advice
}

/// What to say about a name that a module of the library no longer has.
pub(crate) fn without_a_place(path: &str, name: &str) -> Option<Advice> {
    removed(path, name, name)
}

fn removed(path: &str, name: &str, shown: &str) -> Option<Advice> {
    let moved = find(library::MOVED, path, name)?;
    let is_said = moved.to.is_none() && !moved.why.is_empty();
    is_said.then(|| Advice::Note(gone(shown, moved.why)))
}

fn gone(name: &str, why: &str) -> String {
    format!("`{name}` was removed: {why}")
}

/// Whether every module knows the name, also in the prelude itself.
fn is_in_prelude(program: Program<'_>, to: Place<'_>) -> bool {
    let of_prelude = |prelude| program.given(prelude, program.symbols.intern(to.name));
    program.modules.prelude().and_then(of_prelude).is_some()
}

/// Whether the module of a new place declares the name for others.
fn can_be_imported(program: Program<'_>, to: Place<'_>) -> bool {
    let name = program.symbols.intern(to.name);
    let given = |file| program.given(file, name).is_some();
    let module = program.modules.find_in_library(to.module);
    !is_in_prelude(program, to) && module.is_some_and(given)
}

/// What to say about a new place besides the import: that there is none, or what is different now.
fn without_import(program: Program<'_>, to: Place<'_>, why: &str) -> Option<String> {
    let name = to.name;
    if is_in_prelude(program, to) {
        return Some(format!(
            "`{name}` needs no import: it can be used everywhere"
        ));
    }
    if to.module != paths::CORE {
        program.modules.find_in_library(to.module)?;
    }
    if !can_be_imported(program, to) {
        // It is found by its type.
        return Some(indexes::by_the_dot(name));
    }
    (!why.is_empty()).then(|| format!("`{name}`: {why}"))
}

/// The imports to write.
fn lines_of(needed: &[Needed<'_>]) -> Vec<String> {
    let lines = needed.iter().map(|needed| {
        let names: Vec<_> = needed.names.iter().map(|(_, name)| *name).collect();
        format!("import {} ({})", needed.module, names.join(", "))
    });
    lines.collect()
}

/// Where the names are, and what to write.
fn sentence(needed: &[Needed<'_>]) -> String {
    let says: Vec<_> = needed.iter().map(Needed::says).collect();
    let lines = lines_of(needed);
    let written: Vec<_> = lines.iter().map(|line| format!("`{line}`")).collect();
    format!("{}: write {}", says.join(", and "), written.join(" and "))
}

impl Needed<'_> {
    /// Where the names are: "`Clock` and `Time` are in `std/time` now".
    fn says(&self) -> String {
        let shown = self.names.iter().map(|(old, new)| {
            if old == new {
                format!("`{old}`")
            } else {
                format!("`{old}`, which is called `{new}`,")
            }
        });
        let shown: Vec<_> = shown.collect();
        let (are, names) = match &shown[..] {
            [only] => ("is", only.clone()),
            [all @ .., last] => ("are", format!("{} and {last}", all.join(", "))),
            [] => ("is", String::new()),
        };
        format!("{names} {are} in `{}` now", self.module)
    }
}

fn replaced(location: Location, message: String, replacement: String) -> Advice {
    Advice::Changes(vec![Hint {
        message,
        edits: vec![Edit::Replace {
            location,
            replacement,
        }],
    }])
}

#[cfg(test)]
mod tests {
    use super::{Moved, Place, find, modules_of};

    const TABLE: &str = "# a comment\n\
        std/clock.{Clock Time} -> std/time.*\n\
        std/clock.at -> std/time.clock_at\n\
        std/clock.Clock.elapsed_nanos !> std/time.Clock.elapsed   # gives a Duration\n\
        std/clock.checked_seconds -> -   # an `if` before it\n\
        std/clock.year !> std/date.year   # `time.to_local(zone)`\n\
        std/clockwork.Clock -> std/wrong.Clock\n\
        std/INT.parse -> std/core.parse\n\
        std/named.* -> -   # HTML says it\n";

    fn moved(module: &'static str, name: &'static str, why: &'static str) -> Moved<'static> {
        let to = Some(Place { module, name });
        Moved { to, why }
    }

    // [MOD-42]
    #[test]
    fn a_name_is_found_alone_among_others_and_in_a_module_that_is_gone() {
        assert_eq!(
            find(TABLE, "std/clock", "Time"),
            Some(moved("std/time", "Time", ""))
        );
        assert_eq!(
            find(TABLE, "std/clock", "at"),
            Some(moved("std/time", "clock_at", ""))
        );
        let year = find(TABLE, "std/clock", "year");
        assert_eq!(
            year,
            Some(moved("std/date", "year", "`time.to_local(zone)`"))
        );
        let why = "an `if` before it";
        let gone = find(TABLE, "std/clock", "checked_seconds");
        assert_eq!(gone, Some(Moved { to: None, why }));
        let why = "HTML says it";
        assert_eq!(
            find(TABLE, "std/named", "row"),
            Some(Moved { to: None, why })
        );
        assert_eq!(
            find(TABLE, "std/u8", "parse"),
            Some(moved("std/core", "parse", ""))
        );
        assert_eq!(find(TABLE, "std/clock", "elapsed_nanos"), None);
        assert_eq!(find(TABLE, "std/cloc", "Clock"), None);
    }

    // [MOD-42]
    #[test]
    fn the_module_with_the_same_word_comes_first_and_then_the_one_with_the_most_names() {
        assert_eq!(modules_of(TABLE, "std/clock"), ["std/time", "std/date"]);
        let table =
            "std/list.{map any all} !> std/core/array.*\nstd/list.List -> std/core/list.List";
        assert_eq!(
            modules_of(table, "std/list"),
            ["std/core/list", "std/core/array"]
        );
    }
}
