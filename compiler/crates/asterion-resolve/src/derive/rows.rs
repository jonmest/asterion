//! The code of derived `FromRow` (PRG-28).

use asterion_span::ItemId;

use crate::code::tree::{ExprId, LocalId};
use crate::derive::code::{Definition, Writer};
use crate::modules::names::Constructor;

impl Writer<'_> {
    /// The record that a row stands for: `Order { id: postgres.column(row, "id") }`. For another
    /// type, the implementation reports that it has no `FromRow`.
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
