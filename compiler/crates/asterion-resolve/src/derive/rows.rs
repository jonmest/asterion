//! The code of derived `FromRow` (PRG-28).

use asterion_span::ItemId;

use crate::code::tree::{ExprId, LocalId};
use crate::derive::code::{Definition, Writer};
use crate::derive::signature;
use crate::modules::names::{Constructor, Names};

/// The function of a module that reads a column of a row.
pub(crate) fn column(names: &Names<'_>, module: &str) -> Option<ItemId> {
    signature::in_library(names, module, "column")
}

impl Writer<'_> {
    /// The record that a row stands for: `Order { id: postgres.column(row, "id") }`. For another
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
