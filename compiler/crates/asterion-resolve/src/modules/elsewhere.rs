//! Finds a name that a module does not have in the modules that it can import, and says which
//! import to write (MOD-31).

use asterion_diag::{Edit, Hint, Location, Report};
use asterion_span::{FileId, NodeId, Symbol};

use crate::modules::item_tree::{Import, ImportedName, Item, ItemKind, Visibility};
use crate::modules::names::{Primitive, Program};
use crate::modules::{other_names, suggest};

/// The most modules that a message names.
const MOST: usize = 3;

/// Types of the prelude whose functions are in a module of their own (MOD-19). The built in types
/// come on top of these.
const TYPES: &[(&str, &str)] = &[
    ("std/array", "Array"),
    ("std/list", "List"),
    ("std/map", "Map"),
    ("std/option", "Option"),
    ("std/result", "Result"),
    ("std/set", "Set"),
];

const VARIANT: &str = "a variant of";

/// What a name is in the module that has it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Role {
    /// A declaration that can be imported.
    Declared,
    /// A variant of a type, an operation of an effect, or a function of a trait, which are used
    /// through their owner. `what` says which.
    Part { what: &'static str, owner: String },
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
}

/// What a message says about a name that is elsewhere.
pub(crate) enum Advice {
    Note(String),
    /// What to write. There are several if several modules have the name.
    Changes(Vec<Hint>),
}

impl Advice {
    pub(crate) fn on(self, report: Report) -> Report {
        match self {
            Self::Note(note) => report.note(note),
            Self::Changes(hints) => hints.into_iter().fold(report, Report::hint),
        }
    }
}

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
    let paths = program.modules.importable_from(from);
    let similar = suggest::similar(&import.path, paths);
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
        };
        if let Some(Advice::Changes(more)) = missing.advice() {
            hints.extend(more);
        }
    }
    (!hints.is_empty()).then_some(Advice::Changes(hints))
}

/// The modules that the file `from` can import and that declare all of `names`.
fn modules_with(program: Program<'_>, from: FileId, names: &[Symbol]) -> Vec<String> {
    let has = |name: Symbol, file| {
        Missing::used(program, from, name).role_in(file) == Some(Role::Declared)
    };
    let modules = usable_modules(program, from).into_iter();
    let found = modules.filter(|(_, file)| names.iter().all(|name| has(*name, *file)));
    found.map(|(path, _)| path).collect()
}

/// The modules that the file `from` can import, with their paths.
fn usable_modules(program: Program<'_>, from: FileId) -> Vec<(String, FileId)> {
    let modules = program.modules;
    let mut usable = modules.importable_files(from);
    usable.retain(|(path, file)| {
        *file != from
            && modules.forbidden_import(from, path).is_none()
            && modules.import_without_target(from, path, *file).is_none()
    });
    usable
}

/// A trait with a function `name`, in a module that the program does not reach yet.
pub struct TraitElsewhere {
    /// The path of the module.
    pub module: String,
    /// The name of the trait.
    pub name: String,
}

/// Finds a trait whose function `name` the file `from` could call after an import of a module that
/// the program does not reach yet. With `on_value`, only a function with `self` counts.
#[must_use]
pub fn trait_elsewhere(
    program: Program<'_>,
    from: FileId,
    name: Symbol,
    on_value: bool,
) -> Option<TraitElsewhere> {
    let name = program.text(name);
    let mut modules = usable_modules(program, from);
    modules.retain(|(_, file)| program.modules.is_left_out(*file));
    modules.retain(|(_, file)| (program.mentions)(*file, &name));
    modules.into_iter().find_map(|(module, file)| {
        let mut items = (program.trees)(file).items.iter();
        items.find_map(|item| {
            let ItemKind::TraitFunction { takes_self } = item.kind else {
                return None;
            };
            let whole = program.text(item.id.name);
            let (owner, function) = whole.split_once('.')?;
            let fits = function == name && (takes_self || !on_value);
            (fits && item.visible_to(from, program.modules)).then(|| TraitElsewhere {
                module: module.clone(),
                name: owner.to_owned(),
            })
        })
    })
}

impl<'program> Missing<'program> {
    /// A name that code uses, and no import.
    pub(crate) fn used(program: Program<'program>, from: FileId, name: Symbol) -> Self {
        Self {
            program,
            from,
            name,
            imported: None,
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

    /// Says what every module knows and has this as its other name (MOD-32), also a variant or an
    /// operation if `parts` says so.
    pub(crate) fn other_name_of_known(&self, parts: bool) -> Option<Advice> {
        let name = self.program.text(self.name);
        let known = self.known_by_other_name(&name, parts);
        other_names::called(&name, &known).map(Advice::Note)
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
            let tree = (self.program.trees)(file);
            let others = tree.known_as(&name, self.from, self.program.modules);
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

    /// What every module knows and people may call `written`.
    fn known_by_other_name(&self, written: &str, parts: bool) -> Vec<String> {
        let modules = self.program.modules;
        let Some(prelude) = modules.prelude() else {
            return Vec::new();
        };
        let tree = (self.program.trees)(prelude);
        let symbols = self.program.symbols;
        let known = tree.known_as(written, self.from, modules);
        let known = known.filter(|other| parts || other.owner.is_none());
        let mut known: Vec<_> = known.map(|other| other.real(symbols)).collect();
        for import in &tree.imports {
            let Some(file) = modules.find(&import.path) else {
                continue;
            };
            let passed_on = |name| import.names.iter().any(|imported| imported.name == name);
            let others = (self.program.trees)(file).known_as(written, self.from, modules);
            let others = others.filter(|other| other.owner.is_none() && passed_on(other.name));
            known.extend(others.map(|other| self.program.text(other.name)));
        }
        known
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

    fn is_upper(&self) -> bool {
        let text = self.program.text(self.name);
        text.starts_with(|first: char| first.is_ascii_uppercase())
    }

    fn found(&self) -> Vec<Found> {
        let modules = usable_modules(self.program, self.from).into_iter();
        let found = modules.filter_map(|(path, file)| {
            let role = self.role_in(file)?;
            Some(Found { role, path })
        });
        found.collect()
    }

    /// What the name is in the module `file`, if code in `from` can use it there.
    fn role_in(&self, file: FileId) -> Option<Role> {
        let name = self.program.text(self.name);
        if !(self.program.mentions)(file, &name) {
            return None;
        }
        let items = &(self.program.trees)(file).items;
        let modules = self.program.modules;
        let visible = |item: &&Item| item.visible_to(self.from, modules);
        let is_it = |item: &Item| item.id.name == self.name && item.has_own_name();
        if items.iter().filter(visible).any(is_it) {
            return Some(Role::Declared);
        }
        let text = |item: &Item| self.program.text(item.id.name);
        let part = |what, owner: &Item| Role::Part {
            what,
            owner: text(owner),
        };
        for item in items.iter().filter(visible) {
            if item.variants(self.from).contains(&self.name) {
                return Some(part(VARIANT, item));
            }
            if let ItemKind::Effect(operations) = &item.kind
                && operations.contains(&self.name)
            {
                return Some(part("an operation of the effect", item));
            }
            // It is called `Encode.encode`.
            if let ItemKind::TraitFunction { .. } = item.kind
                && let Some((owner, function)) = text(item).split_once('.')
                && function == name
            {
                return Some(Role::Part {
                    what: "a function of the trait",
                    owner: owner.to_owned(),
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
        let is_known = passed_on.any(|name| name == self.name)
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
            let file = modules.find(path)?;
            (self.role_in(file)? == Role::Declared).then_some(())
        };
        let mut types: Vec<String> = Vec::new();
        for (path, ty) in TYPES {
            types.extend(has(path).map(|()| (*ty).to_owned()));
        }
        for primitive in Primitive::ALL {
            types.extend(has(&primitive.module()).map(|()| primitive.name().to_owned()));
        }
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
        edits.extend(self.imported.map(Edit::DropImported));
        edits.push(Edit::Import {
            file: self.from,
            path: path.clone(),
            name: Some(imported),
        });
        Hint {
            message: format!("{says}: write `{line}`{place}{then}"),
            edits,
        }
    }

    fn imports(&self, path: &str) -> bool {
        let tree = (self.program.trees)(self.from);
        tree.imports.iter().any(|import| import.path == path)
    }

    /// The whole import of `path` with `name`, together with what the file imports from there
    /// already.
    fn line(&self, path: &str, name: &str) -> String {
        let symbols = self.program.symbols;
        let tree = (self.program.trees)(self.from);
        let present = tree.imports.iter().find(|import| import.path == path);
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
