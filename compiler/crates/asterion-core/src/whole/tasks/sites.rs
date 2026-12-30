//! The places in the code of a function where two functions can run at the same time, for [`super::shared`].

use asterion_span::{ItemId, UnorderedMap};

use crate::built_in::{AsyncOperation, BuiltIn};
use crate::in_place;
use crate::traits::Used;
use crate::tree::{Body, Expr, ExprId, Function, Handler};
use crate::ty::Ty;
use crate::whole::tasks::summary;

/// For each function, the parameters that it only calls in a simulation, where tasks take turns.
pub(super) type Simulated = UnorderedMap<ItemId, Vec<usize>>;

/// A place in a body where functions meet.
pub(super) struct Site<'program> {
    pub(super) at: ExprId,
    pub(super) what: What<'program>,
    /// `Async` and the type parameters among the effects, for the code under the `handle` or for the call.
    pub(super) waits: Vec<Ty>,
}

pub(super) enum What<'program> {
    Handle {
        clauses: Vec<ExprId>,
        value: ExprId,
    },
    Call {
        used: &'program Used,
        arguments: &'program [ExprId],
    },
    /// A declared function as a value, which somebody calls with functions that are not known here.
    Value(&'program Used),
    /// A call of a function value, or an operation, with these functions, of which nobody knows what it does
    /// with them.
    Unknown {
        arguments: Vec<ExprId>,
    },
}

/// How the tasks of some code run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tasks {
    /// At the same time, as far as is known here.
    AtOnce,
    /// One after the other, in a simulation.
    InTurn,
}

/// What each function simulates. `async.simulated` is a built-in function, and others pass what they get to it.
pub(super) fn simulated(functions: &[Function], async_effect: Option<ItemId>) -> Simulated {
    let mut simulated = Simulated::default();
    loop {
        let mut has_more = false;
        for function in functions {
            let own = simulated_by(&function.body, &simulated, async_effect);
            if own.len() > simulated.get(&function.id).map_or(0, Vec::len) {
                simulated.insert(function.id, own);
                has_more = true;
            }
        }
        if !has_more {
            return simulated;
        }
    }
}

/// The parameters that the code uses, and only calls in a simulation.
fn simulated_by(body: &Body, simulated: &Simulated, async_effect: Option<ItemId>) -> Vec<usize> {
    let functions = body.parameters.iter().enumerate();
    let functions = functions
        .filter(|(_, parameter)| matches!(body.variables[**parameter].ty, Ty::Function { .. }));
    let mut left: Vec<_> = functions.map(|(position, one)| (position, *one)).collect();
    if left.is_empty() {
        return Vec::new();
    }
    let mut called = Vec::new();
    for (id, tasks) in contexts(body, simulated, async_effect) {
        let expression = &body.expressions[id];
        if let Expr::Variable(variable) = expression {
            // In a simulation, it can only be passed on, and is then in the same one.
            if tasks == Tasks::AtOnce {
                left.retain(|(_, parameter)| parameter != variable);
            } else {
                called.push(*variable);
            }
        }
    }
    left.retain(|(_, parameter)| called.contains(parameter));
    left.into_iter().map(|(position, _)| position).collect()
}

/// All code of a body with how tasks run there.
fn contexts(
    body: &Body,
    simulated: &Simulated,
    async_effect: Option<ItemId>,
) -> Vec<(ExprId, Tasks)> {
    let mut all = Vec::new();
    let mut open = vec![(body.value, Tasks::AtOnce)];
    while let Some((id, tasks)) = open.pop() {
        all.push((id, tasks));
        let expression = &body.expressions[id];
        let is_built_in = matches!(expression, Expr::BuiltIn { function, .. }
            if *function == BuiltIn::Async(AsyncOperation::Simulate));
        let in_turn: &[usize] = if let Expr::Call { used, .. } = expression {
            simulated.get(&used.function).map_or(&[], Vec::as_slice)
        } else {
            &[]
        };
        // Whoever gets a function and does not wait itself only keeps it, for later and for elsewhere.
        let waits = effects_of(expression).is_some_and(|row| !waits(row, async_effect).is_empty());
        let inside = in_place::children(expression).into_iter().enumerate();
        let inside = inside.map(|(position, link)| {
            let is_closure = matches!(body.expressions[link.expr], Expr::Closure { .. });
            let tasks = if is_built_in || in_turn.contains(&position) {
                Tasks::InTurn
            } else if is_closure && !waits {
                Tasks::AtOnce
            } else {
                tasks
            };
            (link.expr, tasks)
        });
        let mut inside: Vec<_> = inside.collect();
        inside.reverse();
        open.extend(inside);
    }
    all
}

/// The places in the code of a function, where tasks do not take turns.
pub(super) fn sites<'program>(
    body: &'program Body,
    simulated: &Simulated,
    async_effect: Option<ItemId>,
) -> Vec<Site<'program>> {
    let contexts = contexts(body, simulated, async_effect).into_iter();
    let at_once = contexts.filter(|(_, tasks)| *tasks == Tasks::AtOnce);
    at_once
        .filter_map(|(at, _)| site(body, at, async_effect))
        .collect()
}

/// The place that an expression is, if it is one.
fn site(body: &Body, at: ExprId, async_effect: Option<ItemId>) -> Option<Site<'_>> {
    let expression = &body.expressions[at];
    if let Expr::Handle {
        handlers, value, ..
    } = expression
    {
        let waits = waits_in(body, *value, async_effect);
        let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
        let what = What::Handle {
            clauses: clauses.map(|clause| clause.value).collect(),
            value: *value,
        };
        let can_run = !handles_async(body, handlers, async_effect) && !waits.is_empty();
        return can_run.then_some(Site { at, what, waits });
    }
    if let Expr::Function(used) = expression {
        let what = What::Value(used);
        let waits = async_effect.is_some().then(Ty::pure);
        return waits.map(|waits| Site {
            at,
            what,
            waits: vec![waits],
        });
    }
    if let Expr::Call {
        used,
        arguments,
        effects,
    } = expression
    {
        let waits = waits(&effects.row, async_effect);
        let what = What::Call { used, arguments };
        return Some(Site { at, what, waits });
    }
    let (Expr::Apply {
        arguments, effects, ..
    }
    | Expr::Perform {
        arguments, effects, ..
    }) = expression
    else {
        return None;
    };
    let functions = arguments.iter().copied();
    let functions: Vec<ExprId> = functions.filter(|id| can_share(body, *id)).collect();
    let rows = functions.iter().filter_map(|id| row_of(body, *id));
    let rows = rows.chain([&effects.row]);
    let waits: Vec<Ty> = rows.flat_map(|row| waits(row, async_effect)).collect();
    let what = What::Unknown {
        arguments: functions,
    };
    (!waits.is_empty()).then_some(Site { at, what, waits })
}

fn effects_of(expression: &Expr) -> Option<&Ty> {
    if let Expr::Call { effects, .. }
    | Expr::Apply { effects, .. }
    | Expr::BuiltIn { effects, .. }
    | Expr::Perform { effects, .. } = expression
    {
        Some(&effects.row)
    } else {
        None
    }
}

/// The effects of an argument that is a function: one that is written there, a variable, or a choice of these.
fn row_of(body: &Body, id: ExprId) -> Option<&Ty> {
    let expression = &body.expressions[id];
    if let Expr::Closure { effects, .. } = expression {
        return Some(effects);
    }
    if let Expr::Variable(variable) = expression
        && let Ty::Function { effects, .. } = &body.variables[*variable].ty
    {
        return Some(effects);
    }
    if let Expr::Block { value, .. } = expression {
        return row_of(body, *value);
    }
    if let Expr::Match { arms, .. } = expression {
        return arms.iter().find_map(|arm| row_of(body, arm.value));
    }
    None
}

/// Whether an argument can be a function that shares a variable. A variable that can change never holds one (MODE-20).
pub(super) fn can_share(body: &Body, id: ExprId) -> bool {
    let expression = &body.expressions[id];
    if let Expr::Variable(variable) = expression {
        let variable = &body.variables[*variable];
        return !variable.is_mutable && variable.ty.can_be_function();
    }
    if let Expr::Block { value, .. } = expression {
        return can_share(body, *value);
    }
    if let Expr::Match { arms, .. } = expression {
        return arms.iter().any(|arm| can_share(body, arm.value));
    }
    matches!(expression, Expr::Closure { .. })
}

/// `Async` and the type parameters that are among the effects of the calls in some code. What a closure
/// does is in the effects of whoever calls it, unless that one handles it.
fn waits_in(body: &Body, value: ExprId, async_effect: Option<ItemId>) -> Vec<Ty> {
    let mut found: Vec<Ty> = Vec::new();
    let mut open = vec![value];
    while let Some(id) = open.pop() {
        let expression = &body.expressions[id];
        if let Expr::Closure { .. } = expression {
            continue;
        }
        if let Expr::Handle {
            handlers, value, ..
        } = expression
            && handles_async(body, handlers, async_effect)
        {
            // Whoever handles `Async` runs no tasks, but the clauses can.
            let inner = waits_in(body, *value, async_effect);
            found.extend(inner.into_iter().filter(is_unknown));
            let clauses = handlers.iter().flat_map(|handler| handler.clauses.iter());
            open.extend(clauses.map(|clause| clause.value));
            continue;
        }
        if let Some(row) = effects_of(expression) {
            found.extend(waits(row, async_effect));
        }
        let inside = in_place::children(expression);
        open.extend(inside.into_iter().map(|link| link.expr));
    }
    let mut once = Vec::new();
    for ty in found {
        if !once.contains(&ty) {
            once.push(ty);
        }
    }
    once
}

/// `Async` and the effects of a row that are not known here.
fn waits(row: &Ty, async_effect: Option<ItemId>) -> Vec<Ty> {
    let effects = summary::single(row).into_iter();
    effects
        .filter(|ty| is_unknown(ty) || is_async(ty, async_effect))
        .collect()
}

fn handles_async(body: &Body, handlers: &[Handler], async_effect: Option<ItemId>) -> bool {
    let mut handlers = handlers.iter();
    handlers.any(|handler| is_async(&body.variables[handler.variable].ty, async_effect))
}

fn is_async(ty: &Ty, async_effect: Option<ItemId>) -> bool {
    matches!(ty, Ty::Effect { id, .. } if Some(*id) == async_effect)
}

pub(super) fn is_unknown(ty: &Ty) -> bool {
    matches!(ty, Ty::Parameter(_) | Ty::Associated(_))
}
