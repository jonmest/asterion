//! `map_hold` and `map_take` in a step whose function was put into it (TYP-91, EXP-07).
//!
//! `update` of a map holds the map, takes the value out of it, and puts another one there. The value leaves the map only
//! if nothing else has that, so an array in it can grow in place. But the change is one of the held map then, and this
//! pass looks for one of the variable. So the function goes into the step without its hold, and all else happens as for
//! `insert`: the step is changed in place on every target, also in a field and in a variable that a closure shares.
//!
//! Afterwards, the hold comes back where a value can leave the map: for a variable that no closure and no clause shares.
//! In a field or a shared variable, the variable itself still has the map while the function calculates, which could fail
//! or look at it, so the value stays there and is only read.

use std::borrow::Cow;

use asterion_span::UnorderedMap;

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::library::Library;
use crate::in_place::refusals::natively::Shared;
use crate::in_place::tree;
use crate::in_place::variables::Code;
use crate::pattern::Pattern;
use crate::tree::{Body, Effects, Expr, ExprId, Function, Step, VariableId};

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

/// A map in a variable, and a place in it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct At {
    map: VariableId,
    place: VariableId,
}

fn at(body: &Body, arguments: &[ExprId]) -> Option<At> {
    let [map, place, ..] = arguments else {
        return None;
    };
    Some(At {
        map: variable(body, *map)?,
        place: variable(body, *place)?,
    })
}

/// Holds the map again where a value can leave it, and only reads the value everywhere else.
pub(in crate::in_place) fn hold_again(body: &mut Body, library: &Library) {
    let held = held(body);
    let mut taking = Vec::new();
    for (id, expr) in body.expressions.iter() {
        if let Expr::BuiltIn {
            function: TAKE,
            arguments,
            ..
        } = expr
        {
            let at = at(body, arguments);
            // The function of the library itself holds its map.
            if at.is_none_or(|at| held.get(&at.map).is_none()) {
                taking.push((id, at));
            }
        }
    }
    if taking.is_empty() {
        return;
    }
    let code = Code::new(body, library);
    let mut shared = Shared::default();
    for (_, at) in &mut taking {
        *at = at.filter(|at| body.variables[at.map].is_mutable && !shared.has(&code, at.map));
    }
    for (take, at) in taking {
        let is_held = at.is_some_and(|at| hold_at(body, at));
        if !is_held && let Expr::BuiltIn { function, .. } = &mut body.expressions[take] {
            *function = BuiltIn::Collection(CollectionOperation::MapValue);
        }
    }
}

/// Holds the map right after the place in it was found, and lets everything at this place work with what is held. Gives
/// back whether there is a step that finds the place.
fn hold_at(body: &mut Body, at: At) -> bool {
    let mut found = None;
    let mut users = Vec::new();
    for (id, expr) in body.expressions.iter() {
        if let Expr::Block { steps, .. } = expr
            && let Some(position) = steps.iter().position(|step| finds(body, *step, at))
        {
            found = Some((id, position));
        }
        if let Expr::BuiltIn { arguments, .. } = expr
            && self::at(body, arguments) == Some(at)
        {
            users.extend(arguments.first());
        }
    }
    let Some((block, position)) = found else {
        return false;
    };
    let mut own = body.variables[at.map].clone();
    own.is_mutable = false;
    let own = body.variables.alloc(own);
    for user in users {
        body.expressions[user] = Expr::Variable(own);
    }
    let map = body.expressions.alloc(Expr::Variable(at.map));
    let step = Step {
        pattern: body.patterns.alloc(Pattern::Variable(own, None)),
        value: body.expressions.alloc(Expr::BuiltIn {
            function: HOLD,
            arguments: [map].into(),
            effects: Effects::none(),
        }),
    };
    if let Expr::Block { steps, .. } = &mut body.expressions[block] {
        let mut longer = steps.to_vec();
        longer.insert(position + 1, step);
        *steps = longer.into();
    }
    true
}

/// `let place = map_find(map, …)`
fn finds(body: &Body, step: Step, at: At) -> bool {
    let is_place = tree::kept(body, step) == Some(at.place);
    is_place
        && matches!(
            &body.expressions[step.value],
            Expr::BuiltIn {
                function: BuiltIn::Collection(CollectionOperation::MapFind),
                arguments,
                ..
            } if arguments.first().and_then(|map| variable(body, *map)) == Some(at.map)
        )
}
