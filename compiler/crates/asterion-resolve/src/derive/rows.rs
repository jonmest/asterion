//! The code of derived `FromRow` and `FromColumn` (PRG-28).

use asterion_span::ItemId;

use crate::code::tree::{Expr, ExprId, LocalId};
use crate::derive::code::{Definition, Writer};
use crate::derive::signature::{self, DATABASE_TYPES};
use crate::modules::names::{Constructor, Names};

/// The function of a module that reads a column of a row.
pub(crate) fn column(names: &Names<'_>, module: &str) -> Option<ItemId> {
    signature::in_library(names, module, "column")
}

/// The function that calls the check of an `opaque` type with what a column holds.
pub(crate) fn checked(names: &Names<'_>) -> Option<ItemId> {
    signature::in_library(names, DATABASE_TYPES, "checked")
}

impl Writer<'_> {
    /// The value of an `opaque` type that a column holds, after the function `check` of the module
    /// has seen it (MOD-21): `types.checked(FromColumn.from_column(cell), check)`.
    pub(super) fn read_column(&mut self, cell: LocalId, check: ItemId, checked: ItemId) -> ExprId {
        let cell = self.read(cell);
        let inside = self.call(&[cell], self.node);
        let check = self.add(Expr::Function(check), self.node);
        self.call_function(checked, &[inside, check])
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
