//! Which functions with a loop come to the place of their calls for an array of this function: `sum` goes through one,
//! `zip` fills one, and a closure can be called for each element. They come only if their loop becomes one with another,
//! or the array goes away then.

use std::collections::{BTreeMap, BTreeSet};

use asterion_mir::blocks;
use asterion_mir::{Block, Function, LocalId, Statement, Static, Value};

use crate::fresh;
use crate::inline::Inliner;
use crate::loops::counted;

/// The arrays of a function for which others may come.
#[derive(Debug, Default)]
pub(crate) struct Wanted {
    /// The locals with an array that the function fills itself, each with the variable of the array.
    filled: BTreeMap<LocalId, LocalId>,
    /// The results of calls inside of a loop that fills such an array or goes through it, each with the array. As long
    /// as one is a call, nobody knows what it does, and the loop stays as it is.
    called: BTreeMap<LocalId, LocalId>,
    /// The arrays and the results of calls for which no function shall come.
    stays: BTreeSet<LocalId>,
}

/// An array for which the code of a function came.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HandedOn {
    /// The variable of the array.
    pub(crate) array: LocalId,
    /// The same, or the result of the call.
    pub(crate) cause: LocalId,
}

impl Wanted {
    /// Looks at a function again after it changed.
    pub(crate) fn look_at(&mut self, function: &Function, statics: &[Static]) {
        self.filled = filled(function, statics);
        self.called = called(function, &self.filled);
    }

    /// Nothing comes for these any more.
    pub(crate) fn give_up(&mut self, causes: impl IntoIterator<Item = LocalId>) {
        self.stays.extend(causes);
    }

    /// Whether a function fills an array itself.
    pub(crate) fn has_filled(&self) -> bool {
        !self.filled.is_empty()
    }

    /// For what a function with a loop comes to a call: an array that it gets, or the result of the call. `fills` is
    /// the variable of an array that it gives back.
    pub(crate) fn cause(
        &self,
        fills: Option<LocalId>,
        result: LocalId,
        arguments: &[LocalId],
    ) -> Option<LocalId> {
        let mut read = arguments
            .iter()
            .filter_map(|argument| self.filled.get(argument));
        let is_wanted = fills.is_some() || self.called.contains_key(&result);
        let cause = read.next().copied().or(is_wanted.then_some(result))?;
        (!self.stays.contains(&cause)).then_some(cause)
    }

    /// The array that has to go away for it. `fills` is the variable of the array in this function.
    pub(crate) fn handed_on(
        &self,
        cause: LocalId,
        result: LocalId,
        fills: Option<LocalId>,
    ) -> HandedOn {
        let called = self.called.get(&result).copied();
        let of_result = fills.or(called).filter(|_| cause == result);
        HandedOn {
            array: of_result.unwrap_or(cause),
            cause,
        }
    }
}

impl Inliner<'_> {
    /// Whether a function has a loop, or calls a function that could come with one. Most have none.
    pub(crate) fn has_loops(&self, function: &Function) -> bool {
        let mut left = vec![&function.body];
        while let Some(Block(statements)) = left.pop() {
            for statement in statements {
                let is_loop = if let Statement::Let(_, Value::Call(called, _, _)) = statement {
                    self.bodies.get(*called).is_some_and(|body| body.loops > 0)
                } else {
                    matches!(statement, Statement::Loop(..))
                };
                if is_loop {
                    return true;
                }
                left.extend(blocks::inner_blocks(statement));
            }
        }
        false
    }

    /// Whether a function calls another one that fills an array or goes through one that this function fills.
    pub(crate) fn hands_on(&self, function: &Function, wanted: &Wanted) -> bool {
        let mut given = blocks::values_given(&function.body).into_iter();
        given.any(|(_, value)| {
            matches!(value, Value::Call(called, _, _)
            if self.bodies.get(*called).is_some_and(|body| {
                body.loops > 0 && (wanted.has_filled() || body.fills.is_some())
            }))
        })
    }

    /// Puts only the functions with a loop in the place of their calls that go through an array of this function, or that
    /// fill one for it. Gives back these arrays.
    pub(crate) fn inline_handing_on(
        &mut self,
        function: &mut Function,
        wanted: &Wanted,
    ) -> Vec<HandedOn> {
        self.inline_some(function, Some(wanted)).1
    }
}

/// The variable with an array that a function fills in a loop and gives back.
pub(crate) fn given_back(function: &Function, statics: &[Static]) -> Option<LocalId> {
    let Some(Statement::Return(result)) = function.body.0.last() else {
        return None;
    };
    filled(function, statics).get(result).copied()
}

/// The locals that have an array which this function fills in a loop, each with the variable of the array.
fn filled(function: &Function, statics: &[Static]) -> BTreeMap<LocalId, LocalId> {
    let mut arrays = BTreeMap::new();
    let mut left = vec![&function.body];
    while let Some(Block(statements)) = left.pop() {
        for (at, statement) in statements.iter().enumerate() {
            if let Some(array) = counted::empty_array(statements, at, statics) {
                arrays.insert(array, array);
            }
            left.extend(blocks::inner_blocks(statement));
        }
    }
    let is_filled = |array: &LocalId| fresh::sets_in(&function.body.0, *array) == 1;
    arrays.retain(|array, _| is_filled(array));
    let mut copies = BTreeMap::new();
    for (local, value) in blocks::values_given(&function.body) {
        if let Value::Copy(from) = value
            && let Some(array) = arrays.get(from)
        {
            copies.insert(local, *array);
        }
    }
    arrays.extend(copies);
    arrays
}

/// The results of calls inside of a loop that fills one of these arrays or goes through it, each with the array.
fn called(function: &Function, filled: &BTreeMap<LocalId, LocalId>) -> BTreeMap<LocalId, LocalId> {
    let mut called = BTreeMap::new();
    let mut left = vec![&function.body];
    while let Some(Block(statements)) = left.pop() {
        for statement in statements {
            left.extend(blocks::inner_blocks(statement));
            let Statement::Loop(_, body) = statement else {
                continue;
            };
            let values = blocks::values_given(body);
            let read = values
                .iter()
                .flat_map(|(_, value)| blocks::locals_read(value));
            let Some(array) = read.into_iter().find_map(|local| filled.get(&local)) else {
                continue;
            };
            let calls = values
                .iter()
                .filter(|(_, value)| matches!(value, Value::Call(..)));
            called.extend(calls.map(|(local, _)| (*local, *array)));
        }
    }
    called
}
