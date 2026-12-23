//! What the names of types in the code of a module mean, as far as its imports say it.

use std::collections::BTreeMap;

use asterion_syntax::ast::{AstNode, Import, ImportList};
use asterion_syntax::{SyntaxKind, SyntaxNode};

use crate::modules::{Item, Module};

/// The imports of a module.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Names {
    /// The package that the module is in, or nothing for the program itself.
    package: String,
    /// The path of the module that each imported name comes from.
    imported: BTreeMap<String, String>,
    /// The path of each imported module, by the name that the code gives it.
    modules: BTreeMap<String, String>,
}

impl Names {
    pub(crate) fn of(package: &str, file: &SyntaxNode) -> Self {
        let mut names = Self {
            package: package.to_owned(),
            ..Self::default()
        };
        for import in file.children().filter_map(Import::cast) {
            names.add(&import);
        }
        names
    }

    /// The path of an import, and the name after its `as`.
    fn path_and_alias(import: &Import) -> (Vec<String>, Option<String>) {
        let mut parts: Vec<String> = import.path().map(|token| token.text().to_owned()).collect();
        let renamed = parts.iter().position(|part| part == "as");
        let other = renamed.and_then(|at| {
            let name = parts.get(at + 1).cloned();
            parts.truncate(at);
            name
        });
        (parts, other)
    }

    /// The path of an import, as it is written.
    pub(crate) fn path_of(import: &Import) -> String {
        Self::path_and_alias(import).0.join("/")
    }

    /// The paths that a module can have whose import is written like this.
    pub(crate) fn paths(&self, path: &str) -> [String; 2] {
        [format!("{}/{path}", self.package), path.to_owned()]
    }

    fn add(&mut self, import: &Import) {
        let (mut parts, other) = Self::path_and_alias(import);
        let path = parts.join("/");
        let Some(name) = other.or_else(|| parts.pop()) else {
            return;
        };
        self.modules.insert(name, path.clone());
        let list = import.names();
        let list = list.iter().flat_map(ImportList::names);
        for name in list {
            let mut tokens = asterion_syntax::child_tokens(name.syntax());
            if let Some(token) = tokens.find(|token| token.kind() == SyntaxKind::UpperIdent) {
                self.imported.insert(token.text().to_owned(), path.clone());
            }
        }
    }
}

/// The code that names are looked up for: that of an item, or the comment of a module.
#[derive(Clone, Copy)]
pub(crate) struct Place<'modules> {
    names: &'modules Names,
    /// The path of the module that has the code.
    path: &'modules str,
}

impl<'modules> Place<'modules> {
    pub(crate) fn of(module: &'modules Module, item: Option<&'modules Item>) -> Self {
        let passed_on = item.and_then(|item| item.passed_on.as_ref());
        let own = passed_on.and_then(|passed_on| {
            Some(Self {
                names: &passed_on.names,
                path: passed_on.homes.first()?,
            })
        });
        own.unwrap_or(Self {
            names: &module.names,
            path: &module.path,
        })
    }
}

/// The type, effect, or trait that `name` means in the code of `from`, with the name of a module
/// before it, if the code has one.
pub(crate) fn resolve<'modules>(
    modules: &'modules [Module],
    from: Place<'_>,
    before: Option<&str>,
    name: &str,
) -> Option<(&'modules Module, &'modules Item)> {
    let names = from.names;
    let find = |path: &str| {
        let paths = names.paths(path);
        paths.iter().find_map(|path| named(modules, path, name))
    };
    if let Some(before) = before {
        return find(names.modules.get(before)?);
    }
    let of_import = names.imported.get(name).and_then(|path| find(path));
    of_import
        .or_else(|| named(modules, from.path, name))
        .or_else(|| find("prelude"))
}

/// The type, effect, or trait `name` of the module with this path. If an index passes it on, it is
/// there.
fn named<'modules>(
    modules: &'modules [Module],
    path: &str,
    name: &str,
) -> Option<(&'modules Module, &'modules Item)> {
    let is_in = |module: &Module, item: &Item| {
        let mut homes = item.passed_on.iter().flat_map(|passed_on| &passed_on.homes);
        module.path == path || homes.any(|home| home == path)
    };
    modules.iter().find_map(|module| {
        let mut items = module.items.iter();
        let item = items.find(|item| item.is_type() && item.name == name && is_in(module, item))?;
        Some((module, item))
    })
}
