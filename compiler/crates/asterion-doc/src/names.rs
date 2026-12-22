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

    fn add(&mut self, import: &Import) {
        let mut parts: Vec<String> = import.path().map(|token| token.text().to_owned()).collect();
        let renamed = parts.iter().position(|part| part == "as");
        let other = renamed.and_then(|at| {
            let name = parts.get(at + 1).cloned();
            parts.truncate(at);
            name
        });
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

/// The type, effect, or trait that `name` means in the code of `from`, with the name of a module
/// before it, if the code has one.
pub(crate) fn resolve<'modules>(
    modules: &'modules [Module],
    from: &Module,
    before: Option<&str>,
    name: &str,
) -> Option<(&'modules Module, &'modules Item)> {
    let names = &from.names;
    let find = |path: &str| {
        let own = format!("{}/{path}", names.package);
        let paths = [&own, path];
        let module = paths
            .into_iter()
            .find_map(|path| modules.iter().find(|module| module.path == path))?;
        let mut items = module.items.iter();
        let item = items.find(|item| item.is_type() && item.name == name)?;
        Some((module, item))
    };
    if let Some(before) = before {
        return find(names.modules.get(before)?);
    }
    let of_import = names.imported.get(name).and_then(|path| find(path));
    let of_own = || {
        let own = modules.iter().find(|module| module.path == from.path)?;
        let mut items = own.items.iter();
        let item = items.find(|item| item.is_type() && item.name == name)?;
        Some((own, item))
    };
    of_import.or_else(of_own).or_else(|| find("prelude"))
}
