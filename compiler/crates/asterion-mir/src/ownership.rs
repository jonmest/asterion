//! What each value does with references, which the counts and the check of MIR both follow (ARC-14).

use asterion_abi::{Returns, RuntimeFunction};

use crate::tree::LocalId;
use crate::values::{BitOperator, Value};

/// The operands that a value takes over.
#[must_use]
pub fn taken_over(value: &Value) -> Vec<LocalId> {
    match value {
        Value::New { fields, .. } => fields.clone(),
        Value::Closure(_, captured) => captured.clone(),
        Value::Array(elements) => elements.clone(),
        Value::Call(_, arguments, taken) => {
            let arguments = arguments.iter().enumerate();
            let taken = arguments.filter(|(position, _)| taken.has(*position));
            taken.map(|(_, argument)| *argument).collect()
        }
        Value::Runtime(function, arguments) if takes_first(*function) => {
            arguments.first().copied().into_iter().collect()
        }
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
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => Vec::new(),
    }
}

/// Whether a function of the runtime library takes over its first argument, to change it in place if nobody
/// else has it.
#[must_use]
pub fn takes_first(function: RuntimeFunction) -> bool {
    matches!(
        function,
        RuntimeFunction::ArrayPushOwned
            | RuntimeFunction::ArrayConcatOwned
            | RuntimeFunction::ArrayWithOwned
            | RuntimeFunction::ArrayTakeOwned
            | RuntimeFunction::ArrayInsertOwned
            | RuntimeFunction::ArrayRemoveOwned
            | RuntimeFunction::MapPutOwned
            | RuntimeFunction::MapWithoutOwned
            | RuntimeFunction::MapWalkOn
            | RuntimeFunction::TextAppendOwned
    )
}

/// Whether a function of the runtime library takes over its first argument as the value of a stop, whose one reference
/// is in a local without counts. Every other function only borrows what it gets, and keeps what it needs for longer by
/// itself.
#[must_use]
pub fn takes_stop(function: RuntimeFunction) -> bool {
    matches!(
        function,
        RuntimeFunction::DeferLeave | RuntimeFunction::StopReplaced
    )
}

/// The arguments of a function of the runtime library that are always objects. Others can be, too.
#[must_use]
pub fn objects_for_runtime(value: &Value) -> Vec<LocalId> {
    let Value::Runtime(function, arguments) = value else {
        return Vec::new();
    };
    let arguments = arguments.iter().enumerate();
    let objects = arguments.filter(|(at, _)| function.takes_object(*at));
    objects.map(|(_, argument)| *argument).collect()
}

/// Whether a function of the runtime library gets as many arguments as it takes. Nothing is wrong with other values.
#[must_use]
pub fn has_all_arguments(value: &Value) -> bool {
    if let Value::Runtime(function, arguments) = value {
        arguments.len() == function.parameters()
    } else {
        true
    }
}

/// Whether a value only looks a handler up in an object of handlers. It gives the same each time.
#[must_use]
pub fn is_lookup(value: &Value) -> bool {
    matches!(value, Value::Runtime(function, _) if function.returns() == Returns::Lent)
}

/// The key with which a value looks up the handler of one effect, if it does.
#[must_use]
pub fn looked_up_key(value: &Value) -> Option<LocalId> {
    if let Value::Runtime(RuntimeFunction::Handler, arguments) = value
        && let [_, key] = arguments.as_slice()
    {
        Some(*key)
    } else {
        None
    }
}

/// Whether a value runs the code of a `handle` on its fiber, which ends before the `handle` does.
#[must_use]
pub fn runs_handled(value: &Value) -> bool {
    matches!(value, Value::Runtime(RuntimeFunction::FiberStart, _))
}

/// Whether a value can be left out if nobody reads it: computing it changes nothing, cannot fail, and ends.
#[must_use]
pub fn is_pure(value: &Value) -> bool {
    match value {
        Value::Copy(_)
        | Value::Number(_)
        | Value::Static(_)
        | Value::Global(_)
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Float { .. }
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => true,
        Value::Bits { .. } => !gives_signal(value),
        Value::Runtime(..) => is_lookup(value),
        Value::Arithmetic { .. }
        | Value::Negate { .. }
        | Value::Call(..)
        | Value::CallClosure(..) => false,
    }
}

/// Whether computing a value gives a stop signal besides it, which a `Stopped` after it checks: a
/// call of compiled code, of a function of the runtime library that gives back a pair or panics,
/// or arithmetic that panics when the result does not fit (`panics.rs` of `asterion-mir-counts`).
#[must_use]
pub fn gives_signal(value: &Value) -> bool {
    match value {
        Value::Call(..) | Value::CallClosure(..) => true,
        Value::Runtime(function, _) => match function.returns() {
            Returns::Pair | Returns::Panic => true,
            Returns::Nothing | Returns::Word | Returns::Lent => false,
        },
        Value::Arithmetic { number, .. } | Value::Negate { number, .. } => !number.is_float(),
        Value::Bits { operator, .. } => match operator {
            BitOperator::ShiftLeft | BitOperator::ShiftRight => true,
            BitOperator::And | BitOperator::Or | BitOperator::Xor => false,
        },
        Value::Copy(_)
        | Value::Number(_)
        | Value::Static(_)
        | Value::Global(_)
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Float { .. }
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => false,
    }
}

/// The local that a value is read from: a part of its object, or the object itself. The value needs no count for as long
/// as that local keeps its object.
#[must_use]
pub fn read_from(value: &Value) -> Option<LocalId> {
    if let Value::Field(base, _) | Value::Element(base, _) | Value::Copy(base) = value {
        return Some(*base);
    }
    if let Value::Runtime(_, arguments) = value
        && is_lookup(value)
    {
        return arguments.first().copied();
    }
    None
}

/// Whether a value is borrowed from somewhere else, rather than new.
#[must_use]
pub fn is_borrowed(value: &Value) -> bool {
    match value {
        Value::Copy(_) | Value::Global(_) | Value::Field(..) | Value::Element(..) => true,
        // A handler is a part of the object of handlers that it is found in.
        Value::Runtime(..) => is_lookup(value),
        Value::Number(_)
        | Value::Static(_)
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
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Types(_)
        | Value::Token(_) => false,
    }
}

/// The array whose elements or length a runtime function changes in place, or the object that it
/// takes an array out of, if this value calls one. What was borrowed from it may be gone then.
#[must_use]
pub fn changes_argument(value: &Value) -> Option<LocalId> {
    match value {
        Value::Runtime(function, arguments)
            if takes_first(*function) || *function == RuntimeFunction::EmptyPlace =>
        {
            arguments.first().copied()
        }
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
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => None,
    }
}

/// Whether a cell can have another value after a value is computed: other code ran, or the array in it was taken out.
#[must_use]
pub fn changes_cells(value: &Value) -> bool {
    runs_code(value) || empties_place(value)
}

/// Whether a value takes an array out of its place, right before the array changes.
#[must_use]
pub fn empties_place(value: &Value) -> bool {
    matches!(value, Value::Runtime(RuntimeFunction::EmptyPlace, _))
}

/// Whether other code of the program can run while a value is computed, and give a variable in a cell another
/// value: that of a function or a closure, or that of another task or fiber while the runtime library waits or
/// gives a turn back. Only of what the runtime library does with one array, map, or text at once is this known
/// not to be so.
#[must_use]
pub fn runs_code(value: &Value) -> bool {
    match value {
        Value::Call(..) | Value::CallClosure(..) => true,
        Value::Runtime(function, _) => {
            !takes_first(*function) && !is_lookup(value) && *function != RuntimeFunction::EmptyPlace
        }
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
        | Value::Token(_) => false,
    }
}
