//! The state of a loop that a closure makes a new one of in each round, as in `fold`.
//!
//! The closure `fn(all, item) all.push(item)` comes to the step `state = combine(state, item)`. If its parameter
//! became a variable of its own, that would be one more name for the array, and the change would copy it. So the
//! parameter is the variable of the loop itself: `state = state.push(item)`. Nobody can tell the difference,
//! because the loop reads the variable only for the next round and for its result, and the step ends with a new
//! value. If the code is left before, by a failure or a panic, nobody reads the variable any more.

use asterion_span::{ItemId, UnorderedSet};

use crate::copies::body;
use crate::copies::closures::callee::{Callee, State};
use crate::copies::closures::graft::{self, Copied, Known};
use crate::copies::closures::placed::{self, Given};
use crate::copies::closures::returns;
use crate::in_place::{self, Holds, Reach};
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, LoopId, Program, Step, VariableId};
use crate::ty::{Definition, Ty};

/// Notes which closure of a call makes the state of the callee, if that state can have arrays. `None` if there is
/// none, so that the call stays.
pub(super) fn find(
    program: &Program,
    callee: &Callee,
    body: &Body,
    functions: &mut [Option<Given>],
) -> Option<()> {
    let state = callee.state?;
    let given = functions.get_mut(state.function)?.as_mut()?;
    let Expr::Closure {
        parameters, value, ..
    } = &body.expressions[given.expression]
    else {
        return None;
    };
    let own = *parameters.get(state.argument)?;
    let fits = given.is_moved
        && can_grow(program, &body.variables[own].ty)
        && !has_later(body, *value, own);
    given.state = fits.then_some(state);
    fits.then_some(())
}

/// Whether code that runs later, such as that of a closure, has the parameter of a function as well. That code
/// keeps the state of its time, so the parameter has to be a variable of its own.
fn has_later(body: &Body, value: ExprId, parameter: VariableId) -> bool {
    let is_it = |id: &ExprId| body.expressions[*id] == Expr::Variable(parameter);
    let all = body::code_from(body, value, usize::MAX).unwrap_or_default();
    let here = code_here(body, value);
    all.iter().filter(|id| is_it(id)).count() != here.iter().filter(|id| is_it(id)).count()
}

/// Puts the code of a closure into the step of a loop that gives its state a new value.
pub(super) fn put(body: &mut Body, known: Known, copied: &[Copied], of: State) {
    let assign = copied.iter().find_map(|copy| {
        let Expr::Assign { variable, value } = body.expressions[copy.is] else {
            return None;
        };
        (value == known.apply).then_some((copy.is, variable))
    });
    let function = body.expressions[known.function].clone();
    let apply = body.expressions[known.apply].clone();
    if let Some((assign, state)) = assign
        && let Expr::Closure {
            parameters, value, ..
        } = function
        && let Expr::Apply {
            arguments, effects, ..
        } = apply
        && let Some(own) = parameters.get(of.argument).copied()
    {
        // The program calls it as the closure does, also in the name that a person sees in the code of a page.
        let name = body.variables[own].name.clone();
        body.variables[state].name = name;
        body.variables[state].holds = Holds::State;
        placed::move_in(body, value, (known.apply, &effects.handlers));
        for id in code_here(body, value) {
            rename(&mut body.expressions[id], own, state);
        }
        let mut steps = Vec::new();
        for (position, (parameter, argument)) in parameters.iter().zip(&arguments).enumerate() {
            if position != of.argument {
                steps.push(Step {
                    pattern: body.patterns.alloc(Pattern::Variable(*parameter, None)),
                    value: *argument,
                });
            }
        }
        let change = changed(body, state, value);
        body.expressions[assign] = if steps.is_empty() {
            change
        } else {
            Expr::Block {
                steps: steps.into(),
                value: body.expressions.alloc(change),
            }
        };
    }
}

/// The code that gives the state the value of a closure. A `return` of the closure gives it one as well, and
/// leaves the code, which is in a loop that runs once.
fn changed(body: &mut Body, state: VariableId, value: ExprId) -> Expr {
    let returns = returns::returns(body, value);
    if returns.is_empty() {
        return Expr::Assign {
            variable: state,
            value,
        };
    }
    let once = LoopId(graft::loops_of(body));
    let leave = |body: &mut Body, value| {
        // `return all` keeps what the state has. A change to itself would be a second name for the array.
        if body.expressions[value] == Expr::Variable(state) {
            return Expr::Break(once);
        }
        let change = body.expressions.alloc(Expr::Assign {
            variable: state,
            value,
        });
        let step = Step {
            pattern: body.patterns.alloc(Pattern::Any),
            value: change,
        };
        Expr::Block {
            steps: [step].into(),
            value: body.expressions.alloc(Expr::Break(once)),
        }
    };
    for id in returns {
        if let Expr::Return(value) = body.expressions[id] {
            body.expressions[id] = leave(body, value);
        }
    }
    let last = leave(body, value);
    Expr::Loop {
        id: once,
        body: body.expressions.alloc(last),
    }
}

fn rename(expression: &mut Expr, from: VariableId, to: VariableId) {
    if let Expr::Variable(variable) | Expr::Assign { variable, .. } = expression
        && *variable == from
    {
        *variable = to;
    }
}

/// The code that runs where it is written, and not that of closures, clauses, and `defer`.
fn code_here(body: &Body, start: ExprId) -> Vec<ExprId> {
    let mut seen = UnorderedSet::default();
    let mut all = Vec::new();
    let mut left = vec![start];
    while let Some(id) = left.pop() {
        if seen.insert(id) {
            all.push(id);
            let children = in_place::children(&body.expressions[id]).into_iter();
            let here = children.filter(|link| link.reach == Reach::Here);
            left.extend(here.map(|link| link.expr));
        }
    }
    all
}

/// Whether a value of a type can have an array or a text in it, which gets longer when something is added.
fn can_grow(program: &Program, ty: &Ty) -> bool {
    let mut seen: UnorderedSet<ItemId> = UnorderedSet::default();
    let mut left = vec![ty];
    while let Some(ty) = left.pop() {
        if let Ty::Array(_) | Ty::String = ty {
            return true;
        }
        if let Ty::Named { id, .. } = ty
            && seen.insert(*id)
        {
            let mut types = program.declared.types.iter();
            let declared = types.find(|declared| declared.id == *id);
            match declared.map(|declared| &declared.definition) {
                Some(Definition::Record(fields)) => {
                    left.extend(fields.iter().map(|field| &field.ty));
                }
                Some(Definition::Sum(variants)) => {
                    let fields = variants.iter().flat_map(|variant| &variant.fields);
                    left.extend(fields.map(|field| &field.ty));
                }
                Some(Definition::Wrapper(inner)) => left.push(inner),
                None => {}
            }
        }
        left.extend(ty.parts());
    }
    false
}
