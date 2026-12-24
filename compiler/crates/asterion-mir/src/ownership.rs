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
        | Value::Reusable { .. }
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::Types(_)
        | Value::Token(_) => Vec::new(),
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
            Returns::Nothing | Returns::Word => false,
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
        | Value::Reusable { .. }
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

/// Whether a value is borrowed from somewhere else, rather than new.
#[must_use]
pub fn is_borrowed(value: &Value) -> bool {
    match value {
        Value::Copy(_) | Value::Global(_) | Value::Field(..) | Value::Element(..) => true,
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
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Reusable { .. }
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
        Value::Runtime(
            RuntimeFunction::ArrayPushOwned
            | RuntimeFunction::ArrayConcatOwned
            | RuntimeFunction::ArrayWithOwned
            | RuntimeFunction::ArrayTakeOwned
            | RuntimeFunction::ArrayInsertOwned
            | RuntimeFunction::ArrayRemoveOwned
            | RuntimeFunction::MapPutOwned
            | RuntimeFunction::MapWithoutOwned
            | RuntimeFunction::TextAppendOwned
            | RuntimeFunction::EmptyPlace,
            arguments,
        ) => arguments.first().copied(),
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
        | Value::Reusable { .. }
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

/// Whether a runtime function can call code of the program, such as a closure.
#[must_use]
pub fn calls_closure(value: &Value) -> bool {
    match value {
        Value::Runtime(function, _) => matches!(
            function,
            RuntimeFunction::ArraySortBy
                | RuntimeFunction::ArrayPlaces
                | RuntimeFunction::MapFind
                | RuntimeFunction::CatchPanic
                | RuntimeFunction::FiberStart
                | RuntimeFunction::FiberSuspend
                | RuntimeFunction::AsyncSleep
                | RuntimeFunction::AsyncScope
                | RuntimeFunction::AsyncSpawn
                | RuntimeFunction::AsyncCheck
                | RuntimeFunction::AsyncTimeout
                | RuntimeFunction::AsyncSimulate
                | RuntimeFunction::WithSystem
                | RuntimeFunction::AsyncLocked
                | RuntimeFunction::AsyncLockedNow
        ),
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
        | Value::New { .. }
        | Value::Reusable { .. }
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
