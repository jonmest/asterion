//! Changes to fields, calls, and array functions that can free or change a borrowed value.

use std::collections::BTreeSet;

use crate::mistake::{Place, What};
use crate::state::Held;
use crate::walk::Walker;
use asterion_mir::LocalId;
use asterion_mir::Value;
use asterion_mir::ownership;

impl Walker<'_, '_> {
    /// Records that values that can keep or change an object have used a local.
    pub(crate) fn note_escapes(&mut self, value: &Value, place: Place) {
        match value {
            Value::Copy(source) => self.touch(*source, place),
            Value::Call(_, arguments, _) | Value::Runtime(_, arguments) => {
                for argument in arguments {
                    self.touch(*argument, place);
                }
            }
            Value::CallClosure(closure, arguments) => {
                self.touch(*closure, place);
                for argument in arguments {
                    self.touch(*argument, place);
                }
            }
            Value::Number(_)
            | Value::Static(_)
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::New { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::Field(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::Types(_)
            | Value::Token(_) => {}
        }
    }

    /// Invalidates borrowed values that a call or an array function can change.
    pub(crate) fn invalidate_changed(&mut self, value: &Value, place: Place) {
        match value {
            value @ Value::Runtime(..) => {
                // An array that is taken over changes only if this was its last reference, and then it is gone here.
                if let Some(first) = ownership::changes_argument(value)
                    && ownership::taken_over(value).is_empty()
                {
                    self.invalidate(first, place);
                }
                if ownership::changes_cells(value) {
                    self.invalidate_cells(place);
                }
            }
            Value::Call(..) | Value::CallClosure(..) => self.invalidate_cells(place),
            Value::Copy(_)
            | Value::Number(_)
            | Value::Static(_)
            | Value::Global(_)
            | Value::Arithmetic { .. }
            | Value::Negate { .. }
            | Value::Compare { .. }
            | Value::Not(_)
            | Value::Convert { .. }
            | Value::Wrapping { .. }
            | Value::Bits { .. }
            | Value::Float { .. }
            | Value::New { .. }
            | Value::Closure(..)
            | Value::Array(_)
            | Value::Field(..)
            | Value::Tag(_)
            | Value::Length(_)
            | Value::Element(..)
            | Value::Types(_)
            | Value::Token(_) => {}
        }
    }

    /// What goes into a new object stays for as long as that one does. A local without counts that stands for an
    /// object which the function lets go of itself has no reference to give to it.
    pub(crate) fn keep(&mut self, value: &Value, place: Place) {
        let (Value::New { fields: parts, .. } | Value::Closure(_, parts) | Value::Array(parts)) =
            value
        else {
            return;
        };
        for part in parts {
            let is_lent = self.known(*part).is_some_and(|slot| slot.base.is_some());
            if is_lent && !self.is_counted(*part) {
                self.reporter
                    .about(Some(*part), Some(place), What::LentAsObject);
            }
        }
    }

    /// Code that runs has a value while it runs. Without a reference of its own, the value stays only if what it was
    /// read from stays as it is, and a cell does not: that code can change it.
    pub(crate) fn lend(&mut self, local: LocalId, place: Place) {
        let mut next = Some(local);
        let mut seen = BTreeSet::new();
        while let Some(current) = next.filter(|current| seen.insert(*current)) {
            let Some(slot) = self.known(current) else {
                return;
            };
            if slot.held != Held::Borrowed {
                return;
            }
            next = slot.base;
            if let Some(cell) = next.filter(|base| self.cells.contains_key(base)) {
                self.reporter
                    .about(Some(local), Some(place), What::LentFromCell { cell });
                return;
            }
        }
    }

    /// Invalidates borrowed values backed by each cell, because a call can change it.
    pub(crate) fn invalidate_cells(&mut self, place: Place) {
        let cells: Vec<LocalId> = self.cells.keys().copied().collect();
        for cell in cells {
            self.invalidate(cell, place);
        }
    }
}

/// Remembers the base of a borrowed field, element, or copy that the counts kept borrowed.
pub(crate) fn remember_base(walker: &mut Walker<'_, '_>, local: LocalId, value: &Value) {
    let base = match value {
        Value::Field(base, _) | Value::Element(base, _) | Value::Copy(base) => Some(*base),
        Value::Number(_)
        | Value::Static(_)
        | Value::Global(_)
        | Value::Arithmetic { .. }
        | Value::Negate { .. }
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Bits { .. }
        | Value::Float { .. }
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Types(_)
        | Value::Token(_) => None,
    };
    // Without counts, it can still stand for an object, and needs what it was read from just as well.
    let is_object = if let Value::Copy(from) = value {
        walker.is_counted(*from)
    } else if let Value::Field(object, field) = value {
        walker.made.holds_object(*object, *field)
    } else {
        false
    };
    if let Some(base) = base
        && (walker.is_counted(local) || is_object)
    {
        walker.set_base(local, base);
    }
}
