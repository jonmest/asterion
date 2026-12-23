//! The code of derived `FromRow`, `FromColumn`, and `ToPart` (PRG-28), and of `FromCsv` and `FromField`
//! (PRG-50).

use asterion_span::ItemId;
use asterion_spec::library::paths::{CSV, DATABASE_TYPES};

use crate::code::tree::{Expr, ExprId, LocalId};
use crate::derive::code::{Definition, Writer};
use crate::derive::signature::{self, Derivable};
use crate::modules::names::{Constructor, Names};

impl Writer<'_> {
    /// What the function of the trait gives for its parameter `value`: the row, the cell, the text of a
    /// field, or the value that is written. `check` is the function of an `opaque` type.
    pub(super) fn of_rows(
        &mut self,
        definition: &Definition,
        value: LocalId,
        check: Option<ItemId>,
        names: &Names<'_>,
    ) -> Option<ExprId> {
        let find = |module, name| signature::in_library(names, module, name);
        if self.of == Derivable::FromColumn {
            let read = self.column_of(definition, value, names)?;
            let Some(check) = check else {
                return Some(read);
            };
            let check = self.add(Expr::Function(check), self.node);
            Some(self.call_function(find(DATABASE_TYPES, "checked")?, &[read, check]))
        } else if self.of == Derivable::FromField {
            let name = self.read(value);
            let unknown = find(CSV, "unknown_variant")?;
            Some(self.choice_named(definition.choices()?, name, unknown, None))
        } else if self.of == Derivable::ToPart {
            let name = self.name_of_choice(definition.choices()?, value);
            Some(self.call(&[name], self.node))
        } else {
            let column = find(self.of.module()?, "column")?;
            Some(self.read_row(definition, value, column))
        }
    }

    /// The value of a type that a column holds: `FromColumn.from_column(cell)`, which gives the value
    /// inside of an `opaque` type, or the name of a variant if all of them hold nothing.
    fn column_of(
        &mut self,
        definition: &Definition,
        cell: LocalId,
        names: &Names<'_>,
    ) -> Option<ExprId> {
        let cell = self.read(cell);
        let value = self.call(&[cell], self.node);
        let Some(all) = definition.choices() else {
            return Some(value);
        };
        let unknown = signature::in_library(names, DATABASE_TYPES, "unknown_variant")?;
        Some(self.choice_named(all, value, unknown, None))
    }

    /// The record that a row stands for: `Order { id: database.column(row, "id") }`. For another
    /// type, the implementation reports that it has no trait for rows.
    fn read_row(&mut self, definition: &Definition, row: LocalId, column: ItemId) -> ExprId {
        let fields = match definition {
            Definition::Record(fields) => fields.as_slice(),
            Definition::Variants(_) => &[],
        };
        let constructor = Constructor::Type(self.ty);
        self.record(constructor, fields.iter().copied(), row, column)
    }
}
