//! Finds a name that a module does not have in the modules that it can import, and says which
//! import to write (MOD-31).

use asterion_diag::{Edit, Hint, Location, Report};
use asterion_span::{FileId, ItemId, NodeId, Symbol};
use asterion_spec::library;

use crate::modules::checks::indexes;
use crate::modules::item_tree::{ImportedName, Item, ItemKind, Visibility};
use crate::modules::names::Program;
use crate::modules::passed_on::Given;
use crate::modules::{item_tree, suggest};

/// The most modules that a message names.
const MOST: usize = 3;

const VARIANT: &str = "a variant of";

const OPERATION: &str = "an operation of the effect";

/// What a name is in the module that has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Role {
    /// A declaration that can be imported.
    Declared,
    /// A variant of a type, an operation of an effect, or a function of a trait, which are used
    /// through their owner. `what` says which.
    Part { what: &'static str, owner: String },
}

/// The declaration that a name of a module stands for or belongs to, and which of the two.
pub(super) struct Meant {
    pub(super) item: ItemId,
    pub(super) role: Role,
}

/// A module that has a name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Found {
    role: Role,
    path: String,
}

/// Where a name is missing, and which one.
#[derive(Clone, Copy)]
pub(crate) struct Missing<'program> {
    pub(crate) program: Program<'program>,
    /// The file that uses it.
    pub(crate) from: FileId,
    pub(crate) name: Symbol,
    /// The import that should have brought it, if one names it.
    pub(crate) imported: Option<Location>,
    /// Who that import passes the name on to (MOD-33).
    pub(crate) visibility: Visibility,
}

/// What a message says about a name that is elsewhere.
pub(crate) enum Advice {
    Note(String),
    /// What `written` is called here.
    Names {
        note: String,
        written: String,
        names: Vec<String>,
    },
    /// What to write. There are several if several modules have the name.
    Changes(Vec<Hint>),
}

impl Advice {
    pub(crate) fn on(self, report: Report) -> Report {
        match self {
            Self::Note(note) => report.note(note),
            Self::Names {
                note,
                written,
                names,
            } => suggest::with_names(report.note(note), &written, &names),
            Self::Changes(hints) => hints.into_iter().fold(report, Report::hint),
        }
    }
}

/// A module that has a declaration, and what is known of it.
pub(super) struct Place<T> {
    pub(super) item: Option<ItemId>,
    pub(super) file: FileId,
    pub(super) found: T,
}

/// Leaves out the modules whose declaration another one of them passes on (MOD-34).
pub(super) fn outermost<T>(program: Program<'_>, places: Vec<Place<T>>) -> Vec<T> {
    let all: Vec<_> = places
        .iter()
        .map(|place| (place.item, place.file))
        .collect();
    let is_outermost = |place: &Place<T>| {
        let Some(id) = place.item else { return true };
        let homes = program.modules.homes(id);
        let last = homes.filter(|home| all.contains(&(Some(id), *home))).last();
        last.is_none_or(|last| last == place.file)
    };
    let places = places.into_iter().filter(is_outermost);
    places.map(|place| place.found).collect()
}

/// The modules that the file `from` can import and that have something for it, with their paths. An
/// index that needs `from` itself is not one of them, because it cannot be imported there (MOD-05).
#[must_use]
pub fn usable_modules(program: Program<'_>, from: FileId) -> Vec<(String, FileId)> {
    let modules = program.modules;
    let mut usable = modules.importable_files(from);
    usable.retain(|(path, file)| {
        *file != from
            && modules.forbidden_import(from, path).is_none()
            && modules.import_without_target(from, path, *file).is_none()
            && has_something_for(program, from, *file)
    });
    usable
}

/// The paths of the modules that have something for the file `from`.
#[must_use]
pub fn importable_paths(program: Program<'_>, from: FileId) -> Vec<String> {
    let mut files = program.modules.importable_files(from);
    files.retain(|(_, file)| has_something_for(program, from, *file));
    files.into_iter().map(|(path, _)| path).collect()
}

/// Whether the file `from` can import something from the module in `file`.
fn has_something_for(program: Program<'_>, from: FileId, file: FileId) -> bool {
    let modules = program.modules;
    if modules.package_of(file) != modules.package_of(from) {
        return program.has_something_for_others(file);
    }
    modules.passed_by(file).is_empty() || !indexes::leads_to(&program, file, from)
}

impl<'program> Missing<'program> {
    /// A name that code uses, and no import.
    pub(crate) fn used(program: Program<'program>, from: FileId, name: Symbol) -> Self {
        Self {
            program,
            from,
            name,
            imported: None,
            visibility: Visibility::Private,
        }
    }

    /// Says for each module that has the name which import brings it. `None` if there is none, or
    /// if there are so many that the list would not help.
    pub(crate) fn advice(&self) -> Option<Advice> {
        if let Some(known) = self.known_everywhere() {
            return Some(Advice::Changes(vec![known]));
        }
        if let Some(of) = self.function_of_a_type() {
            return Some(Advice::Note(of));
        }
        self.imports_of(self.found())
    }

    /// The same for a function that code looks for in the module `file`. An operation of an effect
    /// of another module only has the same name.
    pub(crate) fn advice_in(&self, file: FileId) -> Option<Advice> {
        let own = self.program.modules.path_of(file);
        let mut found = self.found();
        found.retain(|found| {
            self.is_upper() || found.role == Role::Declared || Some(&found.path) == own.as_ref()
        });
        self.imports_of(found)
    }

    /// The imports that bring the name, unless they are too many.
    fn imports_of(&self, mut found: Vec<Found>) -> Option<Advice> {
        if found.is_empty() || (!self.is_upper() && found.len() > MOST) {
            return None;
        }
        found.sort();
        found.truncate(MOST);
        let hints = found.iter().map(|found| self.hint(found));
        Some(Advice::Changes(hints.collect()))
    }

    /// Says which type, effect, or trait of a module that can be imported has this as its other
    /// name (MOD-32).
    pub(crate) fn other_name(&self) -> Option<Advice> {
        if !self.is_upper() {
            return None;
        }
        let name = self.program.text(self.name);
        let mut modules = usable_modules(self.program, self.from);
        modules.retain(|(_, file)| (self.program.mentions)(*file, &name));
        let hints = modules.into_iter().flat_map(|(path, file)| {
            let others = self.program.known_as(file, &name, self.from).into_iter();
            let others = others.filter(|other| other.owner.is_none());
            let hints = others.map(|other| {
                let other = self.program.text(other.name);
                let line = self.line(&path, &other);
                Hint {
                    message: format!("`{name}` is called `{other}` in `{path}`: write `{line}`"),
                    edits: vec![Edit::Import {
                        file: self.from,
                        path: path.clone(),
                        name: Some(other),
                    }],
                }
            });
            hints.collect::<Vec<_>>()
        });
        let hints: Vec<_> = hints.take(MOST).collect();
        (!hints.is_empty()).then_some(Advice::Changes(hints))
    }

    /// Says which import brings the module with this name, which stands before a dot.
    pub(crate) fn as_module(&self) -> Option<Advice> {
        let name = self.program.text(self.name);
        let mut paths = usable_modules(self.program, self.from);
        paths.retain(|(path, _)| path.rsplit('/').next() == Some(&name));
        let hints = paths.into_iter().map(|(path, _)| Hint {
            message: format!("write `import {path}` at the top of the file"),
            edits: vec![Edit::Import {
                file: self.from,
                path,
                name: None,
            }],
        });
        let hints: Vec<_> = hints.collect();
        (!hints.is_empty()).then_some(Advice::Changes(hints))
    }

    /// Says how the module `path` has the name, which is not a declaration of its own there: it is
    /// a variant, an operation, or a function of a trait.
    pub(crate) fn part_of(&self, path: &str, file: FileId) -> Option<Hint> {
        let role = self.role_in(file)?;
        let path = path.to_owned();
        (role != Role::Declared).then(|| self.hint(&Found { role, path }))
    }

    /// Says how to perform the operation with this name of an effect of the module `file`, which was
    /// called like a function of the module.
    pub(crate) fn operation_of(&self, file: FileId) -> Option<Advice> {
        let Some(Role::Part {
            what: OPERATION,
            owner,
        }) = self.role_in(file)
        else {
            return None;
        };
        let name = self.program.text(self.name);
        Some(Advice::Note(format!(
            "`{name}` is an operation of the effect `{owner}`: write `{owner}.{name}(...)`"
        )))
    }

    /// Says how to call a function with this name that belongs to a type of the index `file`, which
    /// does not give it to others by name (MOD-40).
    pub(crate) fn function_of_a_part(&self, file: FileId) -> Option<Advice> {
        let (program, modules) = (self.program, self.program.modules);
        let mut parts = modules.parts_of(file);
        let has_it = |part: FileId| {
            let item = (program.trees)(part).named(self.name);
            item.is_some_and(|item| {
                item.kind == ItemKind::Function && item.visible_to(self.from, modules)
            })
        };
        parts
            .any(has_it)
            .then(|| Advice::Note(indexes::by_the_dot(&program.text(self.name))))
    }

    /// Says that the name is a function of a trait that every module knows, such as `map` of `Iter`,
    /// if the module `file` has the functions of a type that every module knows.
    pub(crate) fn function_of_a_trait(&self, file: FileId) -> Option<Advice> {
        let program = self.program;
        let mut types = library::FUNCTIONS_OF.iter();
        types.find(|known| program.modules.find_in_library(known.module) == Some(file))?;
        let name = program.text(self.name);
        let given = program.all_given(program.modules.prelude()?).into_iter();
        let mut traits = given.filter(|given| given.item.kind == ItemKind::Trait);
        let found = traits.find(|given| {
            let function = format!("{}.{name}", program.text(given.item.id.name));
            let tree = (program.trees)(given.item.id.file);
            tree.named(program.symbols.intern(&function)).is_some()
        })?;
        let of = program.text(found.item.id.name);
        Some(Advice::Note(format!(
            "`{name}` is a function of the trait `{of}`: write `value.{name}(...)`"
        )))
    }

    fn is_upper(&self) -> bool {
        let text = self.program.text(self.name);
        text.starts_with(|first: char| first.is_ascii_uppercase())
    }

    fn found(&self) -> Vec<Found> {
        let modules = usable_modules(self.program, self.from).into_iter();
        let found = modules.filter_map(|(path, file)| {
            let Meant { item, role } = self.meant_in(file)?;
            Some(Place {
                item: Some(item),
                file,
                found: Found { role, path },
            })
        });
        outermost(self.program, found.collect())
    }

    /// What the name is in the module `file`, if code in `from` can use it there.
    fn role_in(&self, file: FileId) -> Option<Role> {
        Some(self.meant_in(file)?.role)
    }

    /// The same, with the declaration.
    pub(super) fn meant_in(&self, file: FileId) -> Option<Meant> {
        let name = self.program.text(self.name);
        if !(self.program.mentions)(file, &name) {
            return None;
        }
        let mut items = self.program.all_given(file);
        items.retain(|given| given.is_for(self.from, self.program.modules));
        let is_it =
            |given: &&Given<'_>| given.item.id.name == self.name && given.item.has_own_name();
        if let Some(given) = items.iter().find(is_it) {
            return Some(Meant {
                item: given.item.id,
                role: Role::Declared,
            });
        }
        let text = |item: &Item| self.program.text(item.id.name);
        let part = |what, owner: &Item| Meant {
            item: owner.id,
            role: Role::Part {
                what,
                owner: text(owner),
            },
        };
        let items = items.iter().map(|given| given.item);
        for item in items {
            if item.variants(self.from).contains(&self.name) {
                return Some(part(VARIANT, item));
            }
            if let ItemKind::Effect(operations) = &item.kind
                && operations.contains(&self.name)
            {
                return Some(part(OPERATION, item));
            }
            // It is called `Encode.encode`.
            if let ItemKind::TraitFunction { .. } = item.kind
                && let Some((owner, function)) = text(item).split_once('.')
                && function == name
            {
                return Some(Meant {
                    item: item.id,
                    role: Role::Part {
                        what: "a function of the trait",
                        owner: owner.to_owned(),
                    },
                });
            }
        }
        None
    }

    /// What to do with the import of a name that needs none (MOD-19).
    fn known_everywhere(&self) -> Option<Hint> {
        let imported = self.imported?;
        let tree = (self.program.trees)(self.program.modules.prelude()?);
        let passed_on = tree.imports.iter().flat_map(|import| &import.names);
        let mut passed_on = passed_on.map(|passed_on| passed_on.name);
        let given = self.program.all_given(self.program.modules.prelude()?);
        let has_variant = |given: &Given<'_>| {
            given.item.id.file != given.module
                && given.item.variants(self.from).contains(&self.name)
        };
        let is_known = passed_on.any(|name| name == self.name)
            || given.iter().any(has_variant)
            || tree.items.iter().any(|item| {
                item.visibility == Visibility::Public
                    && (item.id.name == self.name && item.has_own_name()
                        || item.variants(self.from).contains(&self.name))
            });
        is_known.then(|| Hint {
            message: format!(
                "every module knows `{}`: leave it out of the import",
                self.program.text(self.name)
            ),
            edits: vec![Edit::DropImported(imported)],
        })
    }

    /// What to write for a function in the module of a type that every module knows, such as `sum`
    /// of `std/array`. It needs no import.
    fn function_of_a_type(&self) -> Option<String> {
        if self.is_upper() {
            return None;
        }
        let name = self.program.text(self.name);
        let modules = self.program.modules;
        let has = |path: &str| {
            let role = modules.find(path).and_then(|file| self.role_in(file));
            role == Some(Role::Declared)
        };
        // [MOD-19]
        let types = library::FUNCTIONS_OF.iter();
        let types: Vec<_> = types
            .filter(|known| has(known.module))
            .map(|known| known.name)
            .collect();
        Some(match &types[..] {
            [] => return None,
            [ty] => format!(
                "`{name}` belongs to `{ty}`: write `value.{name}(...)`, or `{ty}.{name}(...)` with \
                 the value inside of the parentheses"
            ),
            [_, ..] => format!("`{name}` is called on a value: write `value.{name}(...)`"),
        })
    }

    fn hint(&self, found: &Found) -> Hint {
        let name = self.program.text(self.name);
        let path = &found.path;
        let (imported, says, then) = match &found.role {
            Role::Declared => (
                name.clone(),
                format!("`{name}` is in `{path}`"),
                String::new(),
            ),
            Role::Part { what, owner } => (
                owner.clone(),
                format!("`{name}` is {what} `{owner}` in `{path}`"),
                if *what == VARIANT {
                    format!(", and then `{owner}.{name}`, or only `{name}` where its type is known")
                } else {
                    format!(", and then `{owner}.{name}`")
                },
            ),
        };
        let line = self.line(path, &imported);
        let place = if self.imported.is_none() && !self.imports(path) {
            " at the top of the file"
        } else {
            ""
        };
        let mut edits = Vec::new();
        // An index has an order that only its writer knows.
        if self.visibility == Visibility::Private {
            edits.extend(self.imported.map(Edit::DropImported));
            edits.push(Edit::Import {
                file: self.from,
                path: path.clone(),
                name: Some(imported),
            });
        }
        Hint {
            message: format!("{says}: write `{line}`{place}{then}"),
            edits,
        }
    }

    fn imports(&self, path: &str) -> bool {
        let tree = (self.program.trees)(self.from);
        let mut own = tree.imports.iter().filter(|import| !import.passes_on());
        own.any(|import| import.path == path)
    }

    /// The whole import of `path` with `name`, together with what the file imports from there
    /// already.
    fn line(&self, path: &str, name: &str) -> String {
        if self.visibility != Visibility::Private {
            return format!("{} with {name}", item_tree::head(self.visibility, path));
        }
        let symbols = self.program.symbols;
        let tree = (self.program.trees)(self.from);
        let mut own = tree.imports.iter().filter(|import| !import.passes_on());
        let present = own.find(|import| import.path == path);
        let Some(mut import) = present.cloned() else {
            return format!("import {path} with {name}");
        };
        // The name that this module does not have goes away.
        let is_wrong = |other: Symbol| self.imported.is_some() && other == self.name;
        import.names.retain(|imported| !is_wrong(imported.name));
        let name = symbols.intern(name);
        if !import.names.iter().any(|imported| imported.name == name) {
            import.names.push(ImportedName {
                name,
                node: NodeId::ROOT,
            });
        }
        import.written(path, symbols)
    }
}
