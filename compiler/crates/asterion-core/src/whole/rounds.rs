//! Makes a loop of a function that ends by calling itself with an array, a map, or a text, so that the next
//! step can change that in place (EXP-07, EXP-30).
//!
//! ```text
//! fn go(left, all) = if left == 0 { all } else { go(left - 1, all.push(left)) }
//!
//! fn go(mut left, mut all) = loop {
//!   return if left == 0 { all } else { let next = left - 1; all = all.push(left); left = next; continue }
//! }
//! ```
//!
//! The parameter is the variable of the loop, unless code that runs later has it as well, such as a
//! closure. That code keeps the value of its round, so each round has a variable of its own then. The
//! arguments are calculated in their order. One whose variable a later argument needs waits in a variable,
//! as `left - 1` does here, until all are calculated.
//!
//! All other functions that end by calling themselves are left to the targets, which go back to the start of
//! the code. Only they can do it for a call that passes other types than the function got.

use std::mem;

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::copies;
use crate::in_place::Holds;
use crate::pattern::Pattern;
use crate::tree::{Body, Expr, ExprId, Function, LoopId, Program, Step, Variable, VariableId};
use crate::ty::{Definition, Ty};

impl Program {
    /// The program with a loop in each function that ends by calling itself with a value that can grow.
    #[must_use]
    pub fn with_rounds(mut self) -> Self {
        let mut functions = mem::take(&mut self.functions);
        for function in &mut functions {
            let calls = calls_of(function);
            let body = &mut function.body;
            let changed = changed(body, &calls);
            if (changed.iter()).any(|(_, it)| self.can_grow(&body.variables[*it].ty)) {
                repeat(body, &calls, &changed);
            }
        }
        self.functions = functions;
        self
    }

    /// Whether a value of a type can have an array or a text in it, which gets longer when something is added.
    pub(crate) fn can_grow(&self, ty: &Ty) -> bool {
        let mut seen: UnorderedSet<ItemId> = UnorderedSet::default();
        let mut left = vec![ty];
        while let Some(ty) = left.pop() {
            if let Ty::Array(_) | Ty::String = ty {
                return true;
            }
            if let Ty::Named { id, .. } = ty
                && seen.insert(*id)
            {
                let mut types = self.declared.types.iter();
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
}

/// The calls that end a function by calling it again, if all of them pass the types that it got.
fn calls_of(function: &Function) -> Vec<ExprId> {
    let calls = function.body.tail_calls(function.id);
    let is_same = |id: &ExprId| {
        let Expr::Call { used, .. } = &function.body.expressions[*id] else {
            return false;
        };
        let mut types = function.type_parameters.iter().zip(&used.types);
        types.all(|(name, ty)| {
            let own = Ty::Parameter(name.clone());
            // A row variable is passed on as a row with nothing else in it.
            *ty == own || matches!(ty, Ty::Row(row) if **row == [own])
        })
    };
    if calls.iter().all(is_same) {
        calls
    } else {
        Vec::new()
    }
}

/// The parameters that a round can change, with their positions.
fn changed(body: &Body, calls: &[ExprId]) -> Vec<(usize, VariableId)> {
    let parameters = body.parameters.iter().copied().enumerate();
    let is_changed = |(position, parameter): &(usize, VariableId)| {
        let gives_other = |call: &ExprId| {
            let Expr::Call { arguments, .. } = &body.expressions[*call] else {
                return false;
            };
            let argument = arguments.get(*position).map(|id| &body.expressions[*id]);
            argument != Some(&Expr::Variable(*parameter))
        };
        body.variables[*parameter].is_mutable || calls.iter().any(gives_other)
    };
    parameters.filter(is_changed).collect()
}

/// Puts a loop around the code of a function, which these calls start again.
fn repeat(body: &mut Body, calls: &[ExprId], changed: &[(usize, VariableId)]) {
    let around = LoopId(copies::loops_of(body));
    let code = body.value;
    let mut rounds = Vec::new();
    // The variable of the loop for each position.
    let mut states = UnorderedMap::default();
    for (position, own) in changed {
        if !copies::has_later(body, code, *own) {
            let variable = &mut body.variables[*own];
            if !variable.is_mutable {
                variable.holds = Holds::State;
            }
            variable.is_mutable = true;
            states.insert(*position, *own);
            continue;
        }
        let state = body.variables.alloc(Variable {
            is_mutable: true,
            ..body.variables[*own].clone()
        });
        if let Some(parameter) = body.parameters.get_mut(*position) {
            *parameter = state;
        }
        rounds.push(keep(body, *own, state));
        states.insert(*position, state);
    }
    for call in calls {
        start_again(body, *call, &states, around);
    }
    let ended = body.expressions.alloc(Expr::Return(code));
    let round = if rounds.is_empty() {
        ended
    } else {
        body.expressions.alloc(Expr::Block {
            steps: rounds.into(),
            value: ended,
        })
    };
    body.value = body.expressions.alloc(Expr::Loop {
        id: around,
        body: round,
    });
}

/// Gives the variables of the loop the arguments of a call, and starts the next round.
fn start_again(
    body: &mut Body,
    call: ExprId,
    states: &UnorderedMap<usize, VariableId>,
    around: LoopId,
) {
    let Expr::Call { arguments, .. } = body.expressions[call].clone() else {
        return;
    };
    let mut steps = Vec::new();
    let mut last = Vec::new();
    for (position, argument) in arguments.iter().enumerate() {
        let state = states.get(&position).copied();
        let Some(state) = state.filter(|it| body.expressions[*argument] != Expr::Variable(*it))
        else {
            // A parameter that stays as it is.
            continue;
        };
        let mut later = arguments.iter().skip(position + 1);
        if !later.any(|other| copies::needs(body, *other, state)) {
            steps.push(change(body, state, *argument));
            continue;
        }
        let next = body.variables.alloc(Variable {
            // A debugger does not show it, because no person wrote it.
            name: "_next".to_owned(),
            ty: body.variables[state].ty.clone(),
            is_mutable: false,
            holds: Holds::Value,
        });
        steps.push(Step {
            pattern: body.patterns.alloc(Pattern::Variable(next, None)),
            value: *argument,
        });
        let value = body.expressions.alloc(Expr::Variable(next));
        last.push(change(body, state, value));
    }
    steps.extend(last);
    let again = body.expressions.alloc(Expr::Continue(around));
    body.places.same(again, call);
    body.expressions[call] = Expr::Block {
        steps: steps.into(),
        value: again,
    };
}

/// `variable = value`. It has no place of its own, so a debugger stops only at the arguments.
fn change(body: &mut Body, variable: VariableId, value: ExprId) -> Step {
    Step {
        pattern: body.patterns.alloc(Pattern::Any),
        value: body.expressions.alloc(Expr::Assign { variable, value }),
    }
}

/// `let variable = from`
fn keep(body: &mut Body, variable: VariableId, from: VariableId) -> Step {
    Step {
        pattern: body.patterns.alloc(Pattern::Variable(variable, None)),
        value: body.expressions.alloc(Expr::Variable(from)),
    }
}
