//! The code of derived `FromRow`, `FromColumn`, and `ToPart` (PRG-28), and of `FromCsv` and `FromField`
//! (PRG-50).

use asterion_span::ItemId;

use crate::code::tree::{Expr, ExprId, LocalId};
use crate::derive::code::{Definition, Writer};
use crate::derive::signature::{self, DATABASE_TYPES};
use crate::modules::names::{Constructor, Names};

/// The function of a module that reads a column of a row.
pub(crate) fn column(names: &Names<'_>, module: &str) -> Option<ItemId> {
    signature::in_library(names, module, "column")
}

/// The function that calls the check of an `opaque` type with what a column holds, and the one that
/// refuses the name of a variant.
pub(crate) fn checks(names: &Names<'_>) -> Option<[ItemId; 2]> {
    let find = |name| signature::in_library(names, DATABASE_TYPES, name);
    Some([find("checked")?, find("unknown_variant")?])
}

impl Writer<'_> {
    /// The value of a type that a column holds, after the function `check` of the module has seen it
    /// if the type is `opaque` (MOD-21): `types.checked(FromColumn.from_column(cell), check)`. A value
    /// of a type whose variants all hold nothing is its name, which `unknown` refuses.
    pub(super) fn read_column(
        &mut self,
        definition: &Definition,
        cell: LocalId,
        check: Option<ItemId>,
        [checked, unknown]: [ItemId; 2],
    ) -> ExprId {
        let cell = self.read(cell);
        let mut value = self.call(&[cell], self.node);
        if let Some(all) = definition.choices() {
            value = self.choice_named(all, value, unknown, None);
        }
        let Some(check) = check else { return value };
        let check = self.add(Expr::Function(check), self.node);
        self.call_function(checked, &[value, check])
    }

    /// The record that a row stands for: `Order { id: database.column(row, "id") }`. For another
    /// type, the implementation reports that it has no trait for rows.
    pub(super) fn read_row(
        &mut self,
        definition: &Definition,
        row: LocalId,
        column: ItemId,
    ) -> ExprId {
        let fields = match definition {
            Definition::Record(fields) => fields.as_slice(),
            Definition::Variants(_) => &[],
        };
        let constructor = Constructor::Type(self.ty);
        self.record(constructor, fields.iter().copied(), row, column)
    }
}
