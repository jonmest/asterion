//! What is inside a statement: its blocks, which printing, the panics pass, and `make_slip` walk, and
//! the locals that it names, which the check and the release of locals follow.

use crate::tree::{Block, Class, LocalId, Statement};
use crate::values::{TypeBit, Value};

/// How many statements a block has, counting those inside of others.
pub(crate) fn statements_in(Block(statements): &Block) -> u32 {
    let mut count = 0u32;
    for statement in statements {
        count = count.saturating_add(1);
        for inner in inner_blocks(statement) {
            count = count.saturating_add(statements_in(inner));
        }
    }
    count
}

/// The blocks inside of a statement, in their order.
#[must_use]
pub fn inner_blocks(statement: &Statement) -> Vec<&Block> {
    match statement {
        Statement::If {
            then, otherwise, ..
        } => vec![then, otherwise],
        Statement::Switch { cases, .. } => cases.iter().collect(),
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

/// The values that the `Let`s of a block give, also those in the blocks inside it, with the locals that get them.
#[must_use]
pub fn values_given(block: &Block) -> Vec<(LocalId, &Value)> {
    let mut found = Vec::new();
    let mut left = vec![block];
    while let Some(Block(statements)) = left.pop() {
        for statement in statements {
            if let Statement::Let(local, value) = statement {
                found.push((*local, value));
            }
            left.extend(inner_blocks(statement));
        }
    }
    found
}

/// The locals that a statement names itself, not counting those in the blocks inside it.
#[must_use]
pub fn locals_of(statement: &Statement) -> Vec<LocalId> {
    match statement {
        Statement::Let(local, value) => {
            let mut locals = vec![*local];
            locals.extend(locals_read(value));
            locals
        }
        Statement::Set(local, value)
        | Statement::SetField {
            object: local,
            value,
            ..
        }
        | Statement::Unwind {
            value: local,
            signal: value,
        }
        | Statement::Stopped {
            value: local,
            signal: value,
            ..
        } => vec![*local, *value],
        Statement::TrySet { .. } | Statement::TryPush { .. } => try_locals(statement),
        Statement::Declare(local)
        | Statement::SetGlobal(_, local)
        | Statement::If {
            condition: local, ..
        }
        | Statement::Switch { value: local, .. }
        | Statement::Return(local)
        | Statement::Panic(local, _)
        | Statement::Dup(local)
        | Statement::Drop(local) => vec![*local],
        Statement::Further(locals) => locals.clone(),
        Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_) => Vec::new(),
    }
}

/// The locals of a `TrySet` or `TryPush`.
fn try_locals(statement: &Statement) -> Vec<LocalId> {
    if let Statement::TrySet {
        changed,
        result,
        array,
        position,
        first,
        second,
    } = statement
    {
        let mut locals = vec![*changed, *result, *array, *position, *first];
        locals.extend(second.iter().copied());
        return locals;
    }
    if let Statement::TryPush {
        changed,
        result,
        array,
        first,
        second,
        objects,
    } = statement
    {
        let mut locals = vec![*changed, *result, *array, *first];
        locals.extend(second.iter().copied());
        locals.extend(objects.iter().copied());
        return locals;
    }
    Vec::new()
}

/// The locals that a value reads.
#[must_use]
pub fn locals_read(value: &Value) -> Vec<LocalId> {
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
        | Value::Length(local) => vec![*local],
        Value::Arithmetic { left, right, .. }
        | Value::Compare { left, right, .. }
        | Value::Wrapping { left, right, .. }
        | Value::Bits { left, right, .. }
        | Value::Element(left, right) => vec![*left, *right],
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
        } => arguments.clone(),
        Value::ElementWide {
            array, position, ..
        } => vec![*array, *position],
        Value::CallClosure(closure, arguments) => {
            let mut all = vec![*closure];
            all.extend(arguments.iter().copied());
            all
        }
        Value::Types(bits) => bits
            .iter()
            .filter_map(|bit| match bit {
                TypeBit::From { types, .. } => Some(*types),
                TypeBit::Number | TypeBit::Object | TypeBit::Closing | TypeBit::Nullable => None,
            })
            .collect(),
        Value::Token(Class::Unknown { types, .. }) => vec![*types],
        Value::Number(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Token(Class::Number | Class::Object) => Vec::new(),
    }
}
