//! Reads what the checks of the library need to know about each module.

use std::collections::BTreeSet;

use asterion_syntax::ast::{AstNode, Fn, Import, Item, SourceFile, Visibility};

use crate::Result;
use crate::files::Repository;

/// The folder of the library.
const FOLDER: &str = "stdlib/src/";

/// The words that a file which only passes on ends with.
const INDEX: &str = "/lib";

/// Who can import a module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Audience {
    Everyone,
    /// Only what passes its names on, and other parts.
    Index,
}

/// A file of the library.
pub(super) struct Module {
    /// Its path in imports, such as `std/net/http/inner/read`, and with `lib` at the end if it only
    /// passes on.
    pub(super) path: String,
    pub(super) lines: usize,
    /// The modules that it imports.
    pub(super) imports: Vec<String>,
    /// Those of them whose names it passes on to everybody.
    passes_on: Vec<String>,
    audience: Audience,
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

/// Marks the modules that others pass something on from (MOD-40).
pub(super) fn with_parts(mut modules: Vec<Module>) -> Vec<Module> {
    let passed_on = modules.iter().flat_map(|module| module.passes_on.clone());
    let passed_on: BTreeSet<String> = passed_on.collect();
    for module in &mut modules {
        if passed_on.contains(module.name()) && module.passes_on.is_empty() {
            module.audience = Audience::Index;
        }
    }
    modules
}

impl Module {
    pub(super) fn of(path: &str, text: &str) -> Self {
        let file = SourceFile::cast(asterion_syntax::parse(text).syntax());
        let imports = file.iter().flat_map(SourceFile::imports);
        let passes_on = imports
            .clone()
            .filter(|import| is_public(import.visibility().as_ref()));
        let items = file.iter().flat_map(SourceFile::items);
        let mut about = text.lines().take_while(|line| line.starts_with("///"));
        Self {
            path: path.to_owned(),
            lines: text.lines().count(),
            passes_on: passes_on.map(|import| path_of(&import)).collect(),
            audience: Audience::Everyone,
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
        self.audience == Audience::Everyone && (has_own || !self.passes_on.is_empty())
    }

    pub(super) fn is_index(&self) -> bool {
        self.path.ends_with(INDEX)
    }

    /// What it is about, as one import: a part belongs to the module that passes it on.
    pub(super) fn subject(&self) -> &str {
        let inner = self.path.split_once("/inner/");
        inner.map_or(self.name(), |(subject, _)| subject)
    }

    /// The last word of its name.
    pub(super) fn last_word(&self) -> &str {
        self.name().rsplit('/').next().unwrap_or_default()
    }

    /// The public functions.
    pub(super) fn functions(&self) -> impl Iterator<Item = &Fn> {
        self.items.iter().filter_map(|item| {
            let Item::Fn(function) = item else {
                return None;
            };
            is_public(function.visibility().as_ref()).then_some(function)
        })
    }

    /// The names of the public types, effects, and traits.
    pub(super) fn types(&self) -> impl Iterator<Item = String> {
        self.items.iter().filter_map(|item| {
            let (visibility, name) = match item {
                Item::TypeDecl(declared) => (declared.visibility(), declared.name()),
                Item::Effect(declared) => (declared.visibility(), declared.name()),
                Item::Trait(declared) => (declared.visibility(), declared.name()),
                Item::Fn(_) | Item::Impl(_) | Item::Extern(_) | Item::Const(_) | Item::Test(_) => {
                    return None;
                }
            };
            let name = name.filter(|_| is_public(visibility.as_ref()));
            name.map(|name| name.text().to_owned())
        })
    }
}

/// Whether everybody can use a declaration, and not only the library, as with `pub(pkg)`.
pub(super) fn is_public(visibility: Option<&Visibility>) -> bool {
    visibility.is_some_and(|visibility| visibility.syntax().text() == "pub")
}

fn path_of(import: &Import) -> String {
    let words: Vec<_> = import.path().map(|word| word.text().to_owned()).collect();
    words.join("/")
}
