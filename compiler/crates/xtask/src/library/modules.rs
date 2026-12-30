//! Reads what the checks of the library need to know about each module.

use std::collections::BTreeSet;

use asterion_syntax::SyntaxToken;
use asterion_syntax::ast::{AstNode, Fn, Import, ImportList, Item, SourceFile, Visibility};

use crate::Result;
use crate::files::Repository;

/// The folder of the library.
const FOLDER: &str = "stdlib/src/";

/// The words that a file which only passes on ends with.
const INDEX: &str = "/lib";

/// Names that a module passes on.
#[derive(Clone)]
struct PassedOn {
    /// The module that passes them on.
    index: String,
    from: String,
    names: Vec<String>,
    /// Whether everybody gets them, and not only the library, as with `pub(pkg) import`.
    is_public: bool,
}

/// A file of the library.
pub(super) struct Module {
    /// Its path in imports, such as `std/net/http/route`, and with `lib` at the end if it only
    /// passes on.
    pub(super) path: String,
    pub(super) lines: usize,
    /// The modules that it imports.
    pub(super) imports: Vec<String>,
    passes_on: Vec<PassedOn>,
    /// The names that an index gives to everybody, which have `pub(pkg)` here (MOD-34).
    given_by_index: BTreeSet<String>,
    /// The index that it is a part of, which others import instead (MOD-40).
    index: Option<String>,
    /// All declarations.
    pub(super) items: Vec<Item>,
    /// Whether the comment at its top shows how it is used.
    pub(super) has_example: bool,
}

/// Reads the library, without the prelude, which no program imports.
pub(super) fn read(repository: &Repository) -> Result<Vec<Module>> {
    let files = repository.files(FOLDER.trim_end_matches('/'), "ast")?;
    let files = files.iter().map(|file| {
        let path = file.path.trim_start_matches(FOLDER);
        Module::of(
            &format!("std/{}", path.trim_end_matches(".ast")),
            &file.text,
        )
    });
    let mut modules = with_parts(files.collect());
    modules.retain(|module| module.path != "std/prelude");
    Ok(modules)
}

/// Marks the modules that others pass something on from, and what of them everybody gets (MOD-40).
pub(super) fn with_parts(mut modules: Vec<Module>) -> Vec<Module> {
    let passed_on = modules.iter().flat_map(|module| module.passes_on.clone());
    let mut left: Vec<_> = passed_on.filter(|passed| passed.is_public).collect();
    while let Some(passed) = left.pop() {
        let mut from = modules.iter_mut();
        let Some(module) = from.find(|module| module.name() == passed.from) else {
            continue;
        };
        if !module.passes_on.iter().any(|own| own.is_public) {
            module.index = Some(passed.index.clone());
        }
        for name in passed.names {
            if !module.given_by_index.insert(name.clone()) {
                continue;
            }
            // It can be from another part, which this one passes it on from inside of the library.
            let mut inner = module.passes_on.iter();
            let inner = inner.find(|own| own.names.contains(&name));
            left.extend(inner.map(|inner| PassedOn {
                index: passed.index.clone(),
                names: vec![name],
                ..inner.clone()
            }));
        }
    }
    modules
}

impl Module {
    pub(super) fn of(path: &str, text: &str) -> Self {
        let file = SourceFile::cast(asterion_syntax::parse(text).syntax());
        let imports = file.iter().flat_map(SourceFile::imports);
        let index = path.strip_suffix(INDEX).unwrap_or(path);
        let passes_on = imports.clone().filter_map(|import| {
            let names = import.names();
            let names = names.iter().flat_map(ImportList::names);
            let names = names.filter_map(|name| name.upper().or_else(|| name.lower()));
            Some(PassedOn {
                is_public: is_public(Some(&import.visibility()?)),
                index: index.to_owned(),
                from: path_of(&import),
                names: names.map(|name| name.text().to_owned()).collect(),
            })
        });
        let items = file.iter().flat_map(SourceFile::items);
        let mut about = text.lines().take_while(|line| line.starts_with("///"));
        Self {
            path: path.to_owned(),
            lines: text.lines().count(),
            passes_on: passes_on.collect(),
            given_by_index: BTreeSet::new(),
            index: None,
            imports: imports.map(|import| path_of(&import)).collect(),
            items: items.collect(),
            has_example: about.any(|line| line.contains("```")),
        }
    }

    /// How a program imports it.
    pub(super) fn name(&self) -> &str {
        self.path.strip_suffix(INDEX).unwrap_or(&self.path)
    }

    /// Whether programs can import it, and not only what an index or the prelude passes on.
    pub(super) fn is_for_all(&self) -> bool {
        let has_own = self.functions().next().is_some() || self.types().next().is_some();
        self.index.is_none() && (has_own || self.passes_on.iter().any(|passed| passed.is_public))
    }

    pub(super) fn is_index(&self) -> bool {
        self.path.ends_with(INDEX)
    }

    /// What it is about, as one import: a part belongs to the module that passes it on.
    pub(super) fn subject(&self) -> &str {
        self.index.as_deref().unwrap_or(self.name())
    }

    /// The last word of its name.
    pub(super) fn last_word(&self) -> &str {
        self.name().rsplit('/').next().unwrap_or_default()
    }

    /// Whether everybody can use a declaration with this name.
    pub(super) fn is_open(
        &self,
        visibility: Option<&Visibility>,
        name: Option<&SyntaxToken>,
    ) -> bool {
        let given = name.is_some_and(|name| self.given_by_index.contains(name.text()));
        given || is_public(visibility)
    }

    /// Whether every module knows its types, so that nobody imports it.
    pub(super) fn is_of_prelude(&self) -> bool {
        self.index.as_deref() == Some("std/prelude")
    }

    /// The functions that everybody can use.
    pub(super) fn functions(&self) -> impl Iterator<Item = &Fn> {
        self.items.iter().filter_map(|item| {
            let Item::Fn(function) = item else {
                return None;
            };
            let is_open = self.is_open(function.visibility().as_ref(), function.name().as_ref());
            is_open.then_some(function)
        })
    }

    /// The names of the types, effects, and traits that everybody can use.
    pub(super) fn types(&self) -> impl Iterator<Item = String> {
        self.items.iter().filter_map(|item| {
            let (visibility, name) = match item {
                Item::TypeDecl(declared) => (declared.visibility(), declared.name()),
                Item::Effect(declared) => (declared.visibility(), declared.name()),
                Item::Trait(declared) => (declared.visibility(), declared.name()),
                Item::Fn(_)
                | Item::Impl(_)
                | Item::Extern(_)
                | Item::BuiltInType(_)
                | Item::Const(_)
                | Item::Test(_) => {
                    return None;
                }
            };
            let is_open = self.is_open(visibility.as_ref(), name.as_ref());
            name.filter(|_| is_open).map(|name| name.text().to_owned())
        })
    }
}

/// Whether everybody can use a declaration, and not only the library, as with `pub(pkg)`.
fn is_public(visibility: Option<&Visibility>) -> bool {
    visibility.is_some_and(|visibility| visibility.syntax().text() == "pub")
}

fn path_of(import: &Import) -> String {
    let words: Vec<_> = import.path().map(|word| word.text().to_owned()).collect();
    words.join("/")
}
