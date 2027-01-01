//! What each value does with references, which the counts and the check of MIR both follow (ARC-14).

use asterion_abi::{First, HANDLERS, PlaceStep, Returns, Runs, RuntimeFunction};

use crate::tree::{LocalId, Statement};
use crate::values::{BitOperator, Unfit, Value};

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
        | Value::Absent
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
        | Value::Count { .. }
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::Field(..)
        | Value::Further(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ArrayWide { .. }
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => Vec::new(),
    }
}

/// Whether a function of the runtime library takes over its first argument, to change it in place if nobody
/// else has it.
#[must_use]
pub fn takes_first(function: RuntimeFunction) -> bool {
    function.first() == First::Taken
}

/// Whether a function of the runtime library takes over its first argument as the value of a stop, whose one reference
/// is in a local without counts. Every other function only borrows what it gets, and keeps what it needs for longer by
/// itself.
#[must_use]
pub fn takes_stop(function: RuntimeFunction) -> bool {
    function.first() == First::Stop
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
    matches!(value, Value::Runtime(function, _) if function.is_lookup())
}

/// What a value puts into a new object of handlers, if it makes one.
#[must_use]
pub fn made_of_handlers(value: &Value) -> Option<&[LocalId]> {
    if let Value::New {
        tag: HANDLERS,
        fields,
    } = value
    {
        Some(fields)
    } else {
        None
    }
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

/// Whether a value hands closures to the runtime library that it has at most until the `handle` ends: the code of the
/// `handle`, which it runs, the rest of a clause, which it runs after that code, or a clause that it only compares with
/// others.
#[must_use]
pub fn ends_with_handle(value: &Value) -> bool {
    use RuntimeFunction::{FiberStart, HttpClauseStopped, RestsAdd, RestsRun};
    matches!(
        value,
        Value::Runtime(FiberStart | RestsRun | RestsAdd | HttpClauseStopped, _)
    )
}

/// Whether a value can be left out if nobody reads it: computing it changes nothing, cannot fail, and ends.
#[must_use]
pub fn is_pure(value: &Value) -> bool {
    match value {
        Value::Copy(_)
        | Value::Number(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Float { .. }
        | Value::Count { .. }
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => true,
        Value::Bits { .. } => !gives_signal(value),
        Value::Runtime(function, _) => function.lends(),
        // Who does not take a further word would lose its reference.
        Value::Further(..)
        | Value::Arithmetic { .. }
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
        | Value::Absent
        | Value::Static(_)
        | Value::Global(_)
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Float { .. }
        | Value::Count { .. }
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Further(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => false,
    }
}

/// Whether the statement at `position` is the `Let` of a value that gives a stop signal, and no
/// `Stopped` after it checks the signal. Only `Let`s of other values, `Dup`, and `Drop` may come
/// between the two.
#[must_use]
pub fn is_unchecked(statements: &[Statement], position: usize) -> bool {
    let Some(Statement::Let(_, value)) = statements.get(position) else {
        return false;
    };
    if !gives_signal(value) {
        return false;
    }
    for statement in statements.iter().skip(position + 1) {
        match statement {
            Statement::Stopped { .. } => return false,
            Statement::Let(_, value) if !gives_signal(value) => {}
            Statement::Dup(_) | Statement::Drop(_) => {}
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Panic(..) => return true,
        }
    }
    true
}

/// Whether a value is a calculation that says nothing if its result does not fit, and only gives a stop signal, whose
/// value is no object.
#[must_use]
pub fn stops_quietly(value: &Value) -> bool {
    matches!(
        value,
        Value::Arithmetic {
            unfit: Unfit::Stops,
            ..
        } | Value::Negate {
            unfit: Unfit::Stops,
            ..
        }
    ) && gives_signal(value)
}

/// The local that a value is read from: a part of its object, or the object itself. The value needs no count for as long
/// as that local keeps its object.
#[must_use]
pub fn read_from(value: &Value) -> Option<LocalId> {
    if let Value::Field(base, _) | Value::Element(base, _) | Value::Copy(base) = value {
        return Some(*base);
    }
    if let Value::ElementWide { array, .. } = value {
        return Some(*array);
    }
    if let Value::Runtime(function, arguments) = value
        && function.lends()
    {
        return arguments.first().copied();
    }
    None
}

/// Whether a value is borrowed from somewhere else, rather than new.
#[must_use]
pub fn is_borrowed(value: &Value) -> bool {
    match value {
        Value::Copy(_)
        | Value::Global(_)
        | Value::Field(..)
        | Value::Element(..)
        | Value::ElementWide { .. } => true,
        // A handler is a part of the object of handlers that it is found in, and a value in a map is a part of the map.
        Value::Runtime(function, _) => function.lends(),
        Value::Number(_)
        | Value::Absent
        | Value::Static(_)
        | Value::Arithmetic { .. }
        | Value::Negate { .. }
        | Value::Compare { .. }
        | Value::Not(_)
        | Value::Convert { .. }
        | Value::Wrapping { .. }
        | Value::Bits { .. }
        | Value::Float { .. }
        | Value::Count { .. }
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Further(..)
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
            if matches!(function.first(), First::Taken | First::Changed) =>
        {
            arguments.first().copied()
        }
        Value::Copy(_)
        | Value::Number(_)
        | Value::Absent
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
        | Value::Count { .. }
        | Value::Call(..)
        | Value::CallClosure(..)
        | Value::Runtime(..)
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Further(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => None,
    }
}

/// Whether a cell can have another value after a value is computed: other code ran, or the array in it was taken out.
#[must_use]
pub fn changes_cells(value: &Value) -> bool {
    runs_code(value) || empties_place(value)
}

/// The steps of the way to a place, for `ast_empty_place`.
#[must_use]
pub fn way(path: u64) -> Vec<PlaceStep> {
    let mut steps = Vec::new();
    let mut left = path;
    while let Some((step, rest)) = PlaceStep::first(left) {
        steps.push(step);
        left = rest;
    }
    steps
}

/// The object of a place that a value empties, the way to the place in it, and the position of an element on the way.
#[must_use]
pub fn emptied_place(value: &Value) -> Option<[LocalId; 3]> {
    if let Value::Runtime(RuntimeFunction::EmptyPlace, arguments) = value
        && let [object, path, position] = arguments.as_slice()
    {
        Some([*object, *path, *position])
    } else {
        None
    }
}

/// The array in which a value replaces an element, the position, and the new element.
#[must_use]
pub fn replaced_element(value: &Value) -> Option<[LocalId; 3]> {
    if let Value::Runtime(RuntimeFunction::ArrayWithOwned, arguments) = value
        && let [array, position, item] = arguments.as_slice()
    {
        Some([*array, *position, *item])
    } else {
        None
    }
}

/// Whether a value takes an array out of its place, right before the array changes.
#[must_use]
pub fn empties_place(value: &Value) -> bool {
    matches!(value, Value::Runtime(RuntimeFunction::EmptyPlace, _))
}

/// The object that a value only borrows, and in which it changes something: it takes an array out of its place, or a
/// value out of a map. What was borrowed from that place is gone then, although the object is still there.
#[must_use]
pub fn changed_inside(value: &Value) -> Option<LocalId> {
    let is_changed = |function: &RuntimeFunction| function.first() == First::Changed;
    let changes = matches!(value, Value::Runtime(function, _) if is_changed(function));
    changes_argument(value).filter(|_| changes)
}

/// Whether other code of the program can run while a value is computed, and give a variable in a cell another
/// value: that of a function or a closure, or that of another task or fiber while the runtime library waits or
/// gives a turn back. Only of what the runtime library does with one array, map, or text at once is this known
/// not to be so.
#[must_use]
pub fn runs_code(value: &Value) -> bool {
    match value {
        Value::Call(..) | Value::CallClosure(..) => true,
        Value::Runtime(function, _) => function.runs() == Runs::Program,
        Value::Copy(_)
        | Value::Number(_)
        | Value::Absent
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
        | Value::Count { .. }
        | Value::New { .. }
        | Value::Closure(..)
        | Value::Array(_)
        | Value::ArrayWide { .. }
        | Value::Field(..)
        | Value::Further(..)
        | Value::Tag(_)
        | Value::Length(_)
        | Value::Element(..)
        | Value::ElementWide { .. }
        | Value::Types(_)
        | Value::Token(_) => false,
    }
}
