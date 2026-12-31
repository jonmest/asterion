//! The imports that a change needs for the types that it writes, for the fixes of an editor.

use asterion_diag::{Edit, Fix};
use asterion_resolve::Definition;
use asterion_span::ItemId;

use crate::checker::Checker;
use crate::types::ty::{Ty, TyId};

impl Checker<'_, '_> {
    /// Adds the imports of all types, effects, and traits that these types name and that the
    /// module does not have yet.
    pub(crate) fn with_imports(&self, fix: Fix, types: &[TyId]) -> Fix {
        let mut left = types.to_vec();
        let mut named: Vec<ItemId> = Vec::new();
        while let Some(ty) = left.pop() {
            match self.unifier.get(ty) {
                Ty::Named(item, inside) | Ty::Effect(item, inside) => {
                    named.push(*item);
                    left.extend(inside);
                }
                Ty::Array(inside) => left.push(*inside),
                Ty::Tuple(inside) => left.extend(inside),
                Ty::Function(function) => {
                    left.extend(&function.parameters);
                    left.push(function.result);
                    left.push(function.row);
                }
                Ty::Row(row) => left.extend(&row.effects),
                Ty::Associated(associated) => left.push(associated.of),
                Ty::Error(_)
                | Ty::Primitive(_)
                | Ty::Param(_)
                | Ty::Shared(_)
                | Ty::Variable(_) => {}
            }
        }
        named.sort_by_key(|item| self.text(item.name));
        named.dedup();
        let edits = named.into_iter().filter_map(|item| self.import_of(item));
        edits.fold(fix, Fix::and)
    }

    /// The import of a declaration, if the module cannot write its name yet.
    pub(crate) fn import_of(&self, item: ItemId) -> Option<Edit> {
        let found = self.context.names.find(item.name);
        let is_known = match found {
            Some(
                Definition::Type(known)
                | Definition::Trait(known)
                | Definition::Effect(known)
                | Definition::Function(known)
                | Definition::Const(known),
            ) => known == item,
            Some(
                Definition::Module(_)
                | Definition::Primitive(_)
                | Definition::Array
                | Definition::Error(_),
            )
            | None => false,
        };
        // The prelude has no path, and everyone has its names.
        let path = self.context.program().import_path(item, self.item.file)?;
        (!is_known).then(|| Edit::Import {
            file: self.item.file,
            path,
            name: Some(self.text(item.name)),
        })
    }
}
