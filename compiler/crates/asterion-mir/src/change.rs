//! The locals and the blocks of a statement, to be replaced by others. `blocks.rs` has the same for reading.

use crate::tree::{Block, Class, LocalId, Statement};
use crate::values::{TypeBit, Value};

/// The blocks inside of a statement, in their order.
#[must_use]
pub fn inner_blocks(statement: &mut Statement) -> Vec<&mut Block> {
    match statement {
        Statement::If {
            then, otherwise, ..
        } => vec![then, otherwise],
        Statement::Switch { cases, .. } => cases.iter_mut().collect(),
        Statement::Loop(_, body)
        | Statement::Labeled(_, body)
        | Statement::Stopped { then: body, .. } => vec![body],
        Statement::Let(..)
        | Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::TrySet { .. }
        | Statement::TryPush { .. }
        | Statement::Unwind { .. }
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Further(_)
        | Statement::Panic(..)
        | Statement::Dup(_)
        | Statement::Drop(_) => Vec::new(),
    }
}

/// The locals that a statement reads itself, not those in the blocks inside it, and not the one that it gives a
/// value or whose count it changes.
#[must_use]
pub fn locals_used(statement: &mut Statement) -> Vec<&mut LocalId> {
    match statement {
        Statement::Let(_, value) => locals_read(value),
        Statement::Set(_, value)
        | Statement::SetGlobal(_, value)
        | Statement::If {
            condition: value, ..
        }
        | Statement::Switch { value, .. }
        | Statement::Return(value)
        | Statement::Panic(value, _) => vec![value],
        Statement::Further(locals) => locals.iter_mut().collect(),
        Statement::SetField { object, value, .. } => vec![object, value],
        Statement::TrySet {
            array,
            position,
            first,
            second,
            ..
        } => {
            let mut locals = vec![array, position, first];
            locals.extend(second.iter_mut());
            locals
        }
        Statement::TryPush {
            array,
            first,
            second,
            objects,
            ..
        } => {
            let mut locals = vec![array, first];
            locals.extend(second.iter_mut());
            locals.extend(objects.iter_mut());
            locals
        }
        Statement::Unwind { value, signal } => vec![value, signal],
        Statement::Declare(_)
        | Statement::Stopped { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Dup(_)
        | Statement::Drop(_) => Vec::new(),
    }
}

/// The locals that a statement gives a value, or whose count it changes.
#[must_use]
pub fn locals_given(statement: &mut Statement) -> Vec<&mut LocalId> {
    match statement {
        Statement::Let(local, _)
        | Statement::Declare(local)
        | Statement::Set(local, _)
        | Statement::Dup(local)
        | Statement::Drop(local) => vec![local],
        Statement::TrySet {
            changed, result, ..
        }
        | Statement::TryPush {
            changed, result, ..
        } => vec![changed, result],
        Statement::Stopped { value, signal, .. } => vec![value, signal],
        Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Further(_)
        | Statement::Unwind { .. }
        | Statement::Panic(..) => Vec::new(),
    }
}

/// The locals that a value reads.
#[must_use]
pub fn locals_read(value: &mut Value) -> Vec<&mut LocalId> {
    match value {
        Value::Copy(local)
        | Value::Not(local)
        | Value::Negate { operand: local, .. }
        | Value::Convert { operand: local, .. }
        | Value::Float { operand: local, .. }
        | Value::Count { operand: local, .. }
        | Value::Field(local, _)
        | Value::Tag(local)
        | Value::Further(local, _)
        | Value::Length(local)
        | Value::Token(Class::Unknown { types: local, .. }) => vec![local],
        Value::Arithmetic { left, right, .. }
        | Value::Compare { left, right, .. }
        | Value::Wrapping { left, right, .. }
        | Value::Bits { left, right, .. }
        | Value::Element(left, right) => vec![left, right],
        Value::Call(_, arguments, _)
        | Value::Runtime(_, arguments)
        | Value::New {
            fields: arguments, ..
        }
        | Value::Closure(_, arguments)
        | Value::Array(arguments)
        | Value::ArrayWide {
            elements: arguments,
            ..
        } => arguments.iter_mut().collect(),
        Value::ElementWide {
            array, position, ..
        } => vec![array, position],
        Value::CallClosure(first, others) => [first].into_iter().chain(others).collect(),
        Value::Types(bits) => {
            let from = bits.iter_mut().filter_map(|bit| match bit {
                TypeBit::From { types, .. } => Some(types),
                TypeBit::Number | TypeBit::Object | TypeBit::Closing | TypeBit::Nullable => None,
            });
            from.collect()
        }
        Value::Number(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Token(Class::Number | Class::Object) => Vec::new(),
    }
}
