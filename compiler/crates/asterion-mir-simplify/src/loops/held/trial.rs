//! Assumes that a variable always holds a function from one place in the code, and proves it.

use std::collections::BTreeSet;
use std::mem;

use asterion_mir::{
    Block, Class, Function, FunctionId, GlobalId, LocalId, Statement, Static, StaticId, Taken,
    Value, blocks, change,
};

use crate::loops::held::sources::Sources;
use crate::uses::Uses;

/// Stands for the place that each value of the variable goes to while nothing is proved. No program has so many globals.
/// Every pass keeps what goes to a global, so none of them takes a value apart or leaves it out before it was looked at.
const PROOF: GlobalId = GlobalId(u32::MAX);

/// A variable, and the function that it is assumed to hold.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Assumed {
    pub(crate) variable: LocalId,
    pub(crate) function: FunctionId,
}

/// The next variable that a function calls, of which only one function is known that it can hold, and also something
/// that is not known yet. `given_up` are those for which the assumption was wrong. `can_come` says whether the code of
/// a function can come to its call: without that, nothing more would be known.
pub(crate) fn next(
    function: &Function,
    statics: &[Static],
    blank: StaticId,
    given_up: &BTreeSet<LocalId>,
    can_come: impl Fn(FunctionId) -> bool,
) -> Option<Assumed> {
    let sources = Sources::of(function, statics, blank);
    let uses = Uses::of(function);
    let called = blocks::values_given(&function.body);
    called.into_iter().find_map(|(_, value)| {
        let Value::CallClosure(closure, _) = value else {
            return None;
        };
        let variable = variable_of(function, &uses, *closure)?;
        let held = sources.held(variable);
        let mut functions = held.functions.into_iter();
        let assumed = Assumed {
            variable,
            function: functions.next()?,
        };
        let is_new = !given_up.contains(&variable);
        (is_new && functions.next().is_none() && can_come(assumed.function)).then_some(assumed)
    })
}

/// The variable that a local has its value from: itself, or the one of which it is a copy.
fn variable_of(function: &Function, uses: &Uses, local: LocalId) -> Option<LocalId> {
    let variable = if uses.is_fixed(local) {
        let values = blocks::values_given(&function.body);
        values.into_iter().find_map(|(copy, value)| {
            if let Value::Copy(from) = value
                && copy == local
            {
                Some(*from)
            } else {
                None
            }
        })?
    } else {
        local
    };
    let LocalId(position) = variable;
    let declared = function.locals.get(usize::try_from(position).ok()?)?;
    let is_variable = uses.of_local(variable).sets > 0 && declared.class == Class::Object;
    is_variable.then_some(variable)
}

impl Assumed {
    /// Calls the function wherever something calls the variable, and keeps each value that the variable gets for the
    /// proof.
    pub(crate) fn assume(self, trial: &mut Function) {
        let uses = Uses::of(trial);
        let calls: BTreeSet<LocalId> = blocks::values_given(&trial.body)
            .into_iter()
            .filter_map(|(_, value)| {
                if let Value::CallClosure(closure, _) = value {
                    Some(*closure)
                } else {
                    None
                }
            })
            .filter(|closure| variable_of(trial, &uses, *closure) == Some(self.variable))
            .collect();
        let body = mem::take(&mut trial.body);
        trial.body = self.assumed(body, &calls);
    }

    fn assumed(self, Block(statements): Block, calls: &BTreeSet<LocalId>) -> Block {
        let mut output = Vec::new();
        for mut statement in statements {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.assumed(mem::take(inner), calls);
            }
            if let Statement::Let(_, value) = &mut statement
                && let Value::CallClosure(closure, arguments) = value
                && calls.contains(closure)
            {
                let itself = [*closure].into_iter();
                let arguments = itself.chain(mem::take(arguments)).collect();
                *value = Value::Call(self.function, arguments, Taken::NOTHING);
            }
            let given = if let Statement::Set(local, value)
            | Statement::Let(local, Value::Copy(value)) = &statement
            {
                (*local == self.variable).then_some(*value)
            } else {
                None
            };
            output.extend(given.map(|value| Statement::SetGlobal(PROOF, value)));
            output.push(statement);
        }
        Block(output)
    }

    /// Whether every value that the variable gets is a closure of the function. That is the proof by induction: the first
    /// one is, and what a round makes was found under the assumption that the ones before it are.
    pub(crate) fn is_proved(self, trial: &Function, statics: &[Static], blank: StaticId) -> bool {
        let sources = Sources::of(trial, statics, blank);
        let mut given = Vec::new();
        proofs_in(&trial.body, &mut given);
        given.into_iter().all(|value| {
            let held = sources.held(value);
            !held.has_others
                && held
                    .functions
                    .iter()
                    .all(|function| *function == self.function)
        })
    }
}

/// The values that the variable gets.
fn proofs_in(Block(statements): &Block, found: &mut Vec<LocalId>) {
    for statement in statements {
        if let Statement::SetGlobal(PROOF, value) = statement {
            found.push(*value);
        }
        for inner in blocks::inner_blocks(statement) {
            proofs_in(inner, found);
        }
    }
}

/// Takes out what only the proof needed.
pub(crate) fn forget_proof(Block(statements): &mut Block) {
    statements.retain(|statement| !matches!(statement, Statement::SetGlobal(PROOF, _)));
    for statement in statements {
        for inner in change::inner_blocks(statement) {
            forget_proof(inner);
        }
    }
}
