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
use crate::tree::{Body, Expr, ExprId, Function, LoopId, Program, Variable, VariableId};
use crate::ty::{Definition, Ty};
use crate::whole::together;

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
        let value = body.expressions.alloc(Expr::Variable(state));
        rounds.push(together::step(body, *own, value));
        states.insert(*position, state);
    }
    for call in calls {
        start_again(body, *call, &states, around);
    }
    in_one_block(body, calls);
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

/// Puts the steps that stand for a call into the block that it ends. So `let (all, sum) = state` before the call is
/// in the same block as the change of `state`.
fn in_one_block(body: &mut Body, calls: &[ExprId]) {
    for id in copies::all_code(body) {
        if let Expr::Block { steps, value } = &body.expressions[id]
            && calls.contains(value)
            && let Expr::Block {
                steps: more,
                value: last,
            } = &body.expressions[*value]
        {
            let steps = steps.iter().chain(more).copied().collect();
            body.expressions[id] = Expr::Block {
                steps,
                value: *last,
            };
        }
    }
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
    let changed = arguments.iter().enumerate();
    let changed = changed.filter_map(|(at, argument)| Some((*states.get(&at)?, *argument)));
    let changed: Vec<_> = changed.collect();
    let steps = together::changes(body, &changed, None);
    let again = body.expressions.alloc(Expr::Continue(around));
    body.places.same(again, call);
    body.expressions[call] = Expr::Block {
        steps: steps.into(),
        value: again,
    };
}
