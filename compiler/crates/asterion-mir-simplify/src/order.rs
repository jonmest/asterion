//! The order in which functions are looked at: what a function calls comes before it. Where functions call each
//! other in a circle, the one that is found first comes last.

use std::mem;

use asterion_mir::blocks;
use asterion_mir::{Block, FunctionId, Program, Statement, Static, StaticField, StaticId, Value};

/// All functions of a program.
pub(crate) fn callees_first(program: &Program) -> Vec<FunctionId> {
    let mut order = Vec::new();
    let mut seen = vec![false; program.functions.len()];
    for start in (0..program.functions.len()).filter_map(function_id) {
        // Each function on the way, with what it calls and was not looked at yet.
        let mut way = Vec::new();
        enter(program, start, &mut seen, &mut way);
        while let Some((function, called)) = way.last_mut() {
            if let Some(next) = called.pop() {
                enter(program, next, &mut seen, &mut way);
            } else {
                order.push(*function);
                way.pop();
            }
        }
    }
    order
}

fn enter(
    program: &Program,
    id: FunctionId,
    seen: &mut [bool],
    way: &mut Vec<(FunctionId, Vec<FunctionId>)>,
) {
    let Ok(position) = usize::try_from(id.0) else {
        return;
    };
    let is_new = seen
        .get_mut(position)
        .is_some_and(|seen| !mem::replace(seen, true));
    if is_new && let Some(function) = program.functions.get(position) {
        let mut called = Vec::new();
        functions_in(program, &function.body, &mut called);
        way.push((id, called));
    }
}

/// The functions that a block calls or makes closures of, and those of the static closures that it names.
fn functions_in(program: &Program, Block(statements): &Block, found: &mut Vec<FunctionId>) {
    for statement in statements {
        if let Statement::Let(_, Value::Call(id, _, _) | Value::Closure(id, _)) = statement {
            found.push(*id);
        } else if let Statement::Let(_, Value::Static(id)) = statement {
            functions_of(program, *id, found);
        }
        for inner in blocks::inner_blocks(statement) {
            functions_in(program, inner, found);
        }
    }
}

fn functions_of(program: &Program, StaticId(id): StaticId, found: &mut Vec<FunctionId>) {
    let object = usize::try_from(id).ok();
    let object = object.and_then(|id| program.statics.get(id));
    let Some(Static::Object { fields, .. }) = object else {
        return;
    };
    for field in fields {
        match field {
            StaticField::Code(function) => found.push(*function),
            // An object that stands for a trait holds its functions, and one of handlers their clauses.
            StaticField::Static(id) => functions_of(program, *id, found),
            StaticField::Number(_) => {}
        }
    }
}

/// The number of a function at a position in the program.
fn function_id(position: usize) -> Option<FunctionId> {
    u32::try_from(position).ok().map(FunctionId)
}
