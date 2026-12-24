//! The code of derived `FromRow`, `FromColumn`, `ToRow`, and `ToSql` (PRG-216, PRG-217, PRG-219).

use asterion_span::ItemId;
use asterion_spec::library::paths::{DATABASE_COLUMN, DATABASE_QUERY, DATABASE_ROW};

use crate::code::tree::{Expr, ExprId, LocalId};
use crate::derive::code::{Definition, Writer};
use crate::derive::signature::{self, Derivable};
use crate::modules::names::{Constructor, Names};

impl Writer<'_> {
    /// What the function of the trait gives for its parameter `value`: the row, the cell, or the value that is written. `check` is the function of an `opaque` type, which has no
    /// definition here if it is around another type.
    pub(super) fn of_rows(
        &mut self,
        definition: Option<&Definition>,
        value: LocalId,
        check: Option<ItemId>,
        names: &Names<'_>,
    ) -> Option<ExprId> {
        let find = |module, name| signature::in_library(names, module, name);
        let choices = definition.and_then(Definition::choices);
        match self.of {
            Derivable::FromColumn => {
                let cell = self.read(value);
                let mut read = self.call(&[cell], self.node);
                if let Some(all) = choices {
                    let unknown = find(DATABASE_COLUMN, "unknown_variant")?;
                    read = self.choice_named(all, read, unknown, Some(value));
                }
                let Some(check) = check else {
                    return choices.map(|_| read);
                };
                let check = self.add(Expr::Function(check), self.node);
                let cell = self.read(value);
                let checked = find(DATABASE_COLUMN, "checked")?;
                Some(self.call_function(checked, &[read, check, cell]))
            }
            Derivable::ToSql => {
                let name = self.name_of_choice(choices?, value);
                Some(self.call(&[name], self.node))
            }
            Derivable::ToRow => {
                let embed = find(DATABASE_QUERY, "embed")?;
                Some(self.written_row(definition?, value, embed))
            }
            Derivable::FromRow if definition.is_none() || choices.is_some() => {
                let row = self.read(value);
                Some(self.call_function(find(DATABASE_ROW, "only")?, &[row]))
            }
            Derivable::FromRow => {
                Some(self.read_row(definition?, value, find(DATABASE_ROW, "column")?))
            }
            Derivable::Eq
            | Derivable::Ord
            | Derivable::Debug
            | Derivable::Display
            | Derivable::Encode
            | Derivable::Decode
            | Derivable::Shaped
            | Derivable::Arguments
            | Derivable::ToAttribute
            | Derivable::FromAttribute
            | Derivable::Arbitrary => None,
        }
    }

    /// The record that a row stands for: `Order { id: row.column("id") }`. For another type, the
    /// implementation reports that it has no trait for rows.
    fn read_row(&mut self, definition: &Definition, row: LocalId, column: ItemId) -> ExprId {
        let fields = match definition {
            Definition::Record(fields) => fields.as_slice(),
            Definition::Variants(_) => &[],
        };
        let constructor = Constructor::Type(self.ty);
        self.record(constructor, fields.iter().copied(), row, column)
    }

    /// The columns of a record with their values: `[("id", embed(self.id))]`.
    fn written_row(&mut self, definition: &Definition, value: LocalId, embed: ItemId) -> ExprId {
        let fields = match definition {
            Definition::Record(fields) => fields.as_slice(),
            Definition::Variants(_) => &[],
        };
        let mut entries = Vec::new();
        for field in fields {
            let held = self.field(value, field.name, field.node);
            // At the field, so that a type without `ToSql` is reported there.
            let function = self.add(Expr::Function(embed), field.node);
            let part = self.apply(function, &[held], field.node);
            entries.push(self.entry(&self.symbols.text(field.outside), part));
        }
        self.array(entries)
    }
}
