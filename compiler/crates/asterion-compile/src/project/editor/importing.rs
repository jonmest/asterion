//! What a file could use after another import: names of the standard library, of its package, and
//! of the packages that it uses, for completion. The whole library is ready in every analysis, so
//! this is a walk over the declarations of its modules.

use std::cmp::Ordering;

use asterion_resolve::{Definition, Item, Names};
use asterion_span::FileId;

use crate::compilation::Compilation;
use crate::library::Library;
use crate::project::completion::{self, Asked, Owner};
use crate::project::editor::candidate::{Candidate, NewImport};
use crate::project::members;

/// How many names are offered at most. More letters lead to the others.
const MOST: usize = 60;

/// How well a name fits what was typed, the best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Start,
    /// It starts with the same letters, but they are not all of the same case.
    StartInOtherCase,
    /// A later word of the name does, as in `read_text` for `text`.
    Word,
}

/// Where a module comes from, the nearest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Origin {
    /// The file imports it, for another name.
    Imported,
    Package,
    Dependency,
    Library,
}

/// A name that the file does not have yet.
struct Importable<'analysis> {
    fit: Fit,
    origin: Origin,
    path: String,
    /// The declaration, unless it is the module itself.
    item: Option<&'analysis Item>,
}

/// A module that the file could import, or does.
struct Module {
    path: String,
    file: FileId,
    /// The name that the file uses for it.
    binding: String,
    use_of: Used,
}

/// How a file imports a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Used {
    Never,
    /// Its functions are called with the name of the module.
    WithItsName,
    /// Some of its functions are imported and called without it.
    ByNames,
}

impl Compilation {
    /// The names that start with `word`, or that have a word that does, and that the file can use
    /// after an import. Functions that are called on a value are left out: they come after a dot.
    #[must_use]
    pub fn importable(&self, library: &Library, file: FileId, word: &str) -> Vec<Candidate> {
        let Some(asked) = Asked::new(self, library, file) else {
            return Vec::new();
        };
        let is_upper = word.starts_with(|first: char| first.is_ascii_uppercase());
        if word.is_empty() {
            return Vec::new();
        }
        let modules = modules(&asked);
        let mut found = Vec::new();
        for module in &modules {
            let origin = match module.use_of {
                Used::Never => origin(&asked, module.file),
                Used::WithItsName | Used::ByNames => Origin::Imported,
            };
            let importable = |fit, item| Importable {
                fit,
                origin,
                path: module.path.clone(),
                item,
            };
            if module.use_of == Used::Never
                && !is_upper
                && !is_known(&asked, last(&module.path))
                && let Some(fit) = fit(last(&module.path), word)
                && has_something(&asked, module)
            {
                found.push((importable(fit, None), module));
            }
            for item in asked.given_by(module.file) {
                let name = asked.text_of(item.id.name);
                if let Some(fit) = fit(&name, word)
                    && is_offered(&asked, module, item, &name)
                    && (!is_upper || is_upper_name(&name))
                {
                    found.push((importable(fit, Some(item)), module));
                }
            }
        }
        found.sort_by(|(left, _), (right, _)| compared(&asked, left, right));
        found.truncate(MOST);
        let candidates = found
            .into_iter()
            .filter_map(|(importable, module)| candidate(&asked, module, importable.item));
        candidates.collect()
    }

    /// What can follow `name` and a dot, if an import would bring that name: a module, a type, an
    /// effect, or a trait.
    #[must_use]
    pub fn importable_members(
        &self,
        library: &Library,
        file: FileId,
        name: &str,
    ) -> Option<Vec<Candidate>> {
        let asked = Asked::new(self, library, file)?;
        let mut spots = asked.spots().iter();
        let is_variable = spots.any(|spot| spot.name.as_deref() == Some(name));
        if is_variable || is_known(&asked, name) {
            return None;
        }
        let mut found = Vec::new();
        for module in modules(&asked) {
            let is_new = module.use_of == Used::Never;
            if is_new && last(&module.path) == name {
                let members = members::module(&asked, module.file);
                found.extend(with_import(members, &module.path, None));
            }
            let named = asked.kept.symbols.find(name);
            let mut items = asked.given_by(module.file).into_iter();
            let item = items.find(|item| {
                Some(item.id.name) == named && is_offered(&asked, &module, item, name)
            });
            if let Some(item) = item.filter(|_| is_upper_name(name)) {
                let members = members::of_item(&asked, item);
                found.extend(with_import(members, &module.path, Some(name)));
            }
        }
        (!found.is_empty()).then_some(found)
    }
}

/// The functions that a value of a type could be called with after an import of the trait that they
/// belong to.
pub(crate) fn functions_to_import(asked: &Asked<'_>, owner: Owner) -> Vec<Candidate> {
    let modules = modules(asked);
    let mut found = Vec::new();
    for of in members::traits_to_import(asked, owner) {
        let path = asked.import_path(of);
        let module = modules
            .iter()
            .find(|module| Some(&module.path) == path.as_ref());
        let Some(module) = module else { continue };
        let name = asked.text_of(of.name);
        let functions = members::functions_on_value(asked, of);
        found.extend(with_import(functions, &module.path, Some(&name)));
    }
    found
}

fn with_import(
    candidates: Vec<Candidate>,
    path: &str,
    name: Option<&str>,
) -> impl Iterator<Item = Candidate> {
    candidates.into_iter().map(move |candidate| Candidate {
        import: Some(NewImport {
            path: path.to_owned(),
            name: name.map(str::to_owned),
        }),
        ..candidate
    })
}

/// The modules that the file can import, with how it does.
fn modules(asked: &Asked<'_>) -> Vec<Module> {
    let usable = |names: &Names<'_>| asterion_resolve::usable_modules(names.program, asked.from);
    let usable = asked.with_names(usable).unwrap_or_default();
    let imports = &asked.tree(asked.from).imports;
    let modules = usable.into_iter().map(|(path, file)| {
        let mut own = imports.iter().filter(|import| !import.passes_on());
        let import = own.find(|import| import.path == path);
        let binding = import.and_then(|import| import.binding);
        let use_of = import.map_or(Used::Never, |import| {
            let mut names = import.names.iter();
            let is_lower = |name: String| !is_upper_name(&name);
            if names.any(|imported| is_lower(asked.text_of(imported.name))) {
                Used::ByNames
            } else {
                Used::WithItsName
            }
        });
        Module {
            binding: binding.map_or_else(|| last(&path).to_owned(), |name| asked.text_of(name)),
            path,
            file,
            use_of,
        }
    });
    modules.collect()
}

fn origin(asked: &Asked<'_>, file: FileId) -> Origin {
    let modules = &asked.kept.modules;
    if modules.is_in_library(file) {
        Origin::Library
    } else if modules.package_of(file) == modules.package_of(asked.from) {
        Origin::Package
    } else {
        Origin::Dependency
    }
}

/// Whether a declaration of a module is something to import: the file can see it and has nothing
/// of that name, and it is not called on a value.
fn is_offered(asked: &Asked<'_>, module: &Module, item: &Item, name: &str) -> bool {
    // Of a module and an index that passes on its names, only one is offered.
    if !item.has_own_name() || asked.import_path(item.id).as_ref() != Some(&module.path) {
        return false;
    }
    if is_upper_name(name) {
        return !is_known(asked, name);
    }
    // A function of a module that is there already is offered with its name, if it was not
    // imported by its own.
    let is_here = module.use_of == Used::ByNames && is_known(asked, name);
    !is_here && !members::is_called_on_value(asked, item)
}

/// Whether a module has more than functions that are called on a value, as `std/core/result` does not:
/// those need no import.
fn has_something(asked: &Asked<'_>, module: &Module) -> bool {
    let mut items = asked.given_by(module.file).into_iter();
    items.any(|item| is_offered(asked, module, item, &asked.text_of(item.id.name)))
}

/// Whether the name stands for something in the file already.
fn is_known(asked: &Asked<'_>, name: &str) -> bool {
    let symbol = asked.kept.symbols.find(name);
    let find = |names: &Names<'_>| symbol.and_then(|symbol| names.find(symbol));
    let found = asked.with_names(find).flatten();
    found.is_some_and(|found| !matches!(found, Definition::Error(_)))
}

fn compared(asked: &Asked<'_>, left: &Importable<'_>, right: &Importable<'_>) -> Ordering {
    // `json` is more likely the module than a function with that name.
    let order = (left.fit, left.item.is_some()).cmp(&(right.fit, right.item.is_some()));
    let order = order.then_with(|| left.origin.cmp(&right.origin));
    order.then_with(|| {
        let name = |one: &Importable<'_>| match one.item {
            Some(item) => asked.text_of(item.id.name),
            None => last(&one.path).to_owned(),
        };
        let (left_name, right_name) = (name(left), name(right));
        let length = left_name.len().cmp(&right_name.len());
        length
            .then_with(|| left_name.cmp(&right_name))
            .then_with(|| left.path.cmp(&right.path))
    })
}

/// What is offered for a module, or for a declaration in it.
fn candidate(asked: &Asked<'_>, module: &Module, item: Option<&Item>) -> Option<Candidate> {
    let import = |name: Option<&str>| {
        let is_new = module.use_of == Used::Never || name.is_some();
        is_new.then(|| NewImport {
            path: module.path.clone(),
            name: name.map(str::to_owned),
        })
    };
    let Some(item) = item else {
        let label = last(&module.path).to_owned();
        return Some(Candidate {
            import: import(None),
            ..Candidate::module(label, &module.path)
        });
    };
    let kind = completion::item_kind(&item.kind)?;
    let found = asked.candidate(item.id, None, kind)?;
    // Types come by their name, and functions stay with their module, unless the file already
    // has functions of it without the module.
    let by_name = is_upper_name(&found.label) || module.use_of == Used::ByNames;
    Some(Candidate {
        import: import(by_name.then_some(found.label.as_str())),
        written: (!by_name).then(|| format!("{}.{}", module.binding, found.label)),
        ..found
    })
}

fn is_upper_name(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_uppercase())
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn fit(name: &str, word: &str) -> Option<Fit> {
    if name.starts_with(word) {
        return Some(Fit::Start);
    }
    let starts = |text: &str| {
        let start = text.get(..word.len());
        start.is_some_and(|start| start.eq_ignore_ascii_case(word))
    };
    if starts(name) {
        return Some(Fit::StartInOtherCase);
    }
    // One letter is in too many names to look for it inside of them.
    let mut letters = name.char_indices().skip(1).zip(name.chars());
    let is_inside = word.len() > 1
        && letters.any(|((at, letter), before)| {
            let is_start = before == '_' || letter.is_uppercase() && before.is_lowercase();
            is_start && name.get(at..).is_some_and(starts)
        });
    is_inside.then_some(Fit::Word)
}
