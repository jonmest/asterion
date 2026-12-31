//! `map_hold` and `map_take` in a step whose function was put into it (TYP-91, EXP-07).
//!
//! `update` of a map holds the map, takes the value out of it, and puts another one there. The value leaves the map only
//! if nothing else has that, so an array in it can grow in place. But the change is one of the held map then, and this
//! pass looks for one of the variable. So the function goes into the step without its hold, and all else happens as for
//! `insert`: the step is changed in place on every target, also in a field and in a variable that a closure shares.
//!
//! In the step, the value is only read. A target that counts who has a map finds out itself where the value can leave
//! it (`asterion-mir-simplify/src/passes/first/taken.rs`).

use std::borrow::Cow;

use asterion_span::UnorderedMap;

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::tree;
use crate::tree::{Body, Expr, ExprId, Function, Step, VariableId};

const HOLD: BuiltIn = BuiltIn::Collection(CollectionOperation::MapHold);
const TAKE: BuiltIn = BuiltIn::Collection(CollectionOperation::MapTake);

/// A function that works with its parameter where it held the map in it.
pub(super) fn without_holds(function: &Function) -> Cow<'_, Function> {
    let body = &function.body;
    let held = held(body);
    if held.is_empty() {
        return Cow::Borrowed(function);
    }
    let mut function = function.clone();
    for (id, expr) in body.expressions.iter() {
        if let Expr::Variable(variable) = expr
            && let Some(of) = held.get(variable)
        {
            function.body.expressions[id] = Expr::Variable(*of);
        }
        if let Expr::Block { steps, value } = expr {
            let steps = steps.iter().copied();
            let steps = steps.filter(|step| hold(body, *step).is_none()).collect();
            let value = *value;
            function.body.expressions[id] = Expr::Block { steps, value };
        }
    }
    Cow::Owned(function)
}

/// The variables that hold a map, each with the variable that had it.
fn held(body: &Body) -> UnorderedMap<VariableId, VariableId> {
    let mut held = UnorderedMap::default();
    for (_, expr) in body.expressions.iter() {
        if let Expr::Block { steps, .. } = expr {
            let holds = steps.iter().filter_map(|step| hold(body, *step));
            for (own, of) in holds {
                held.insert(own, of);
            }
        }
    }
    held
}

/// `let own = map_hold(of)`
fn hold(body: &Body, step: Step) -> Option<(VariableId, VariableId)> {
    let own = tree::kept(body, step)?;
    let Expr::BuiltIn {
        function: HOLD,
        arguments,
        ..
    } = &body.expressions[step.value]
    else {
        return None;
    };
    Some((own, variable(body, *arguments.first()?)?))
}

fn variable(body: &Body, expr: ExprId) -> Option<VariableId> {
    if let Expr::Variable(variable) = body.expressions[expr] {
        Some(variable)
    } else {
        None
    }
}

/// Only reads a value where the code of a function was put into a step, which does not hold the map.
pub(in crate::in_place) fn only_read(body: &mut Body) {
    let held = held(body);
    let mut taking = Vec::new();
    for (id, expr) in body.expressions.iter() {
        if let Expr::BuiltIn {
            function: TAKE,
            arguments,
            ..
        } = expr
        {
            let map = arguments.first().and_then(|map| variable(body, *map));
            // The function of the library itself holds its map.
            if map.is_none_or(|map| held.get(&map).is_none()) {
                taking.push(id);
            }
        }
    }
    for take in taking {
        if let Expr::BuiltIn { function, .. } = &mut body.expressions[take] {
            *function = BuiltIn::Collection(CollectionOperation::MapValue);
        }
    }
}
