//! How a module writes the name of a declaration, for messages that say what to write.

use asterion_diag::Edit;
use asterion_span::{FileId, ItemId};

use crate::modules::names::{Definition, Names};

/// The name of a declaration as a module writes it, with the import that it needs first.
#[derive(Debug, Clone)]
pub struct Written {
    /// `total`, or `shop.total` if the module imports only `shop`.
    pub text: String,
    /// "`import shop` and " if there has to be an import, or else nothing.
    pub import: String,
    /// What adds this import.
    pub edit: Option<Edit>,
}

impl Names<'_> {
    /// How the module `from` writes the name of a declaration. A function that it does not know is called
    /// after its module, and anything else is imported by its name.
    #[must_use]
    pub fn written(&self, item: ItemId, from: FileId) -> Written {
        let program = self.program;
        let name = program.text(item.name);
        if let Some(text) = self.known(item, &name) {
            return Written {
                text,
                import: String::new(),
                edit: None,
            };
        }
        let path = program.import_path(item, from).unwrap_or_default();
        let is_upper = name.starts_with(char::is_uppercase);
        let (text, import) = if is_upper {
            (name.clone(), format!("`import {path} ({name})` and "))
        } else {
            let module = path.rsplit('/').next().unwrap_or_default();
            (format!("{module}.{name}"), format!("`import {path}` and "))
        };
        let edit = Edit::Import {
            file: from,
            path,
            name: is_upper.then_some(name),
        };
        Written {
            text,
            import,
            edit: Some(edit),
        }
    }

    /// The name if the module knows the declaration, alone or with an imported module before it.
    fn known(&self, item: ItemId, name: &str) -> Option<String> {
        if self.find(item.name).and_then(Definition::item) == Some(item) {
            return Some(name.to_owned());
        }
        let mut modules = self.own.names().iter().filter(|module| {
            let Some(Definition::Module(file)) = self.own.find(**module) else {
                return false;
            };
            let given = self.program.given(file, item.name);
            given.is_some_and(|given| given.item.id == item)
        });
        let module = modules.next()?;
        Some(format!("{}.{name}", self.program.text(*module)))
    }
}
