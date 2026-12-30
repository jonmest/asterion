//! Changes to fields, calls, and array functions that can free or change a borrowed value.

use crate::mistake::Place;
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
                if ownership::runs_code(value) {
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
    if let Some(base) = base
        && walker.is_counted(local)
    {
        walker.set_base(local, base);
    }
}
