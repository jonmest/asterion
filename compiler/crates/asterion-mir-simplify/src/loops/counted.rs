//! Knows a loop whose rounds are counted before it begins: `for item in items` over an array, `for n in from..to`, and
//! a loop over any other range.
//!
//! ```text
//! at = copy first                                loop '1 {
//! loop '1 {                                        if more {} else { ..; break '1 }
//!   is_inside = compare less at end                ..
//!   if is_inside {} else { ..; break '1 }          goes_on = compare less zero left
//!   ..                                             set more = goes_on
//!   next = wrapping add at one                     rest = wrapping subtract left step
//!   set at = next                                  set left = rest
//!   ..                                             ..
//! }                                              }
//! ```

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::{
    Block, Compared, Comparison, Function, LabelId, LocalId, Operator, Statement, Static, StaticId,
    Value,
};

use crate::fresh;
use crate::uses::Uses;

/// What the locals of a function are that get one value.
pub(crate) struct Fixed<'function> {
    values: BTreeMap<LocalId, &'function Value>,
    pub(crate) uses: Uses,
    pub(crate) statics: &'function [Static],
}

impl<'function> Fixed<'function> {
    pub(crate) fn of(function: &'function Function, statics: &'function [Static]) -> Self {
        let uses = Uses::of(function);
        let values = blocks::values_given(&function.body).into_iter();
        Self {
            values: values.filter(|(local, _)| uses.is_fixed(*local)).collect(),
            uses,
            statics,
        }
    }

    pub(crate) fn empty_array(&self, statements: &[Statement], start: usize) -> Option<LocalId> {
        empty_array(statements, start, self.statics)
    }

    pub(crate) fn value(&self, local: LocalId) -> Option<&'function Value> {
        self.values.get(&local).copied()
    }

    pub(crate) fn is_number(&self, local: LocalId, wanted: u64) -> bool {
        matches!(self.value(local), Some(Value::Number(number)) if *number == wanted)
    }

    /// Whether a variable gets one other value besides its first.
    fn changes_once(&self, local: LocalId) -> bool {
        self.uses.of_local(local).sets == 1
    }
}

/// How many statements make an empty array for a variable: `empty = array []` (of one word or two)
/// and `array = copy empty`.
pub(crate) const START: usize = 2;

/// The variable that the statements at a position of a block give an empty array.
pub(crate) fn empty_array(
    statements: &[Statement],
    start: usize,
    statics: &[Static],
) -> Option<LocalId> {
    let [
        Statement::Let(empty, value),
        Statement::Let(array, Value::Copy(first)),
    ] = statements.get(start..start + START)?
    else {
        return None;
    };
    (is_empty_array(value, statics) && first == empty).then_some(*array)
}

/// Whether a value is an array without elements, also if it is in the program.
pub(crate) fn is_empty_array(value: &Value, statics: &[Static]) -> bool {
    match value {
        Value::Array(elements) => elements.is_empty(),
        Value::ArrayWide { elements, .. } => elements.is_empty(),
        Value::Static(StaticId(id)) => statics
            .get(usize::try_from(*id).unwrap_or(usize::MAX))
            .is_some_and(
                |object| matches!(object, Static::Array { elements, .. } if elements.is_empty()),
            ),
        _ => false,
    }
}

/// How often a loop runs.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Rounds {
    /// Once for each number that the variable `at` gets, which does not reach `end`.
    UpTo { at: LocalId, end: LocalId },
    /// Once, and then again as often as `step` fits into the first value of the variable `left`. That `left` is a
    /// multiple of `step` is not known here, and neither is that `step` is not zero.
    By { left: LocalId, step: LocalId },
}

/// A loop whose rounds are counted.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Counted {
    pub(crate) label: LabelId,
    pub(crate) rounds: Rounds,
    /// The position of the last statement in its body that counts. Only the test can leave a round before it.
    pub(crate) goes_on: usize,
}

/// The loop that a statement is, if its rounds are counted. A round can still leave it.
pub(crate) fn counted(statement: &Statement, fixed: &Fixed<'_>) -> Option<Counted> {
    let Statement::Loop(label, Block(body)) = statement else {
        return None;
    };
    let (rounds, goes_on) = up_to(body, *label, fixed).or_else(|| by(body, *label, fixed))?;
    let jumps = jumps_to(body.get(..goes_on)?, *label);
    (jumps == 1).then_some(Counted {
        label: *label,
        rounds,
        goes_on,
    })
}

fn up_to(body: &[Statement], label: LabelId, fixed: &Fixed<'_>) -> Option<(Rounds, usize)> {
    let [Statement::Let(is_inside, test), leaves, ..] = body else {
        return None;
    };
    let Value::Compare {
        operator: Comparison::Less,
        compared: Compared::Number(number),
        left: at,
        right: end,
    } = test
    else {
        return None;
    };
    let goes_on = set_in(body, *at, |value| {
        matches!(value, Value::Wrapping { operator: Operator::Add, left, right, .. }
            if (left == at || is_copy_in(body, *left, *at)) && fixed.is_number(*right, 1))
    })?;
    let is_counted = leaves_unless(leaves, *is_inside, label)
        && !number.is_float()
        && fixed.changes_once(*at)
        && fixed.uses.is_fixed(*end);
    is_counted.then_some((Rounds::UpTo { at: *at, end: *end }, goes_on))
}

fn by(body: &[Statement], label: LabelId, fixed: &Fixed<'_>) -> Option<(Rounds, usize)> {
    let Statement::If {
        condition: more, ..
    } = body.first()?
    else {
        return None;
    };
    let left = body.iter().find_map(|statement| {
        if let Statement::Let(
            _,
            Value::Compare {
                left: zero, right, ..
            },
        ) = statement
            && fixed.is_number(*zero, 0)
        {
            Some(*right)
        } else {
            None
        }
    })?;
    let step = body.iter().find_map(|statement| {
        if let Statement::Let(
            _,
            Value::Wrapping {
                left: from, right, ..
            },
        ) = statement
            && *from == left
        {
            Some(*right)
        } else {
            None
        }
    })?;
    let asks = set_in(body, *more, |value| {
        matches!(value, Value::Compare { operator: Comparison::Less, left: zero, right, .. }
            if fixed.is_number(*zero, 0) && *right == left)
    })?;
    let goes_on = set_in(body, left, |value| {
        matches!(value, Value::Wrapping { operator: Operator::Subtract, left: from, right, .. }
            if *from == left && *right == step)
    })?;
    let is_counted = asks < goes_on
        && leaves_unless(body.first()?, *more, label)
        && fixed.changes_once(*more)
        && fresh::sets_in(body, left) == 1
        && fixed.uses.is_fixed(step);
    is_counted.then_some((Rounds::By { left, step }, goes_on))
}

/// Whether each round of a loop gives a local what a variable has in it. A copy from before the loop would be an old one.
/// The variable changes only once in a round, and whoever calculates with the copy comes after it and before that.
fn is_copy_in(body: &[Statement], local: LocalId, variable: LocalId) -> bool {
    body.iter().any(|statement| {
        matches!(statement, Statement::Let(copy, Value::Copy(from)) if *copy == local && *from == variable)
    })
}

/// The position of the statement that gives a variable a value of some form, which the statement before it makes.
fn set_in(body: &[Statement], local: LocalId, has_form: impl Fn(&Value) -> bool) -> Option<usize> {
    let pair = body.windows(2).position(|pair| {
        matches!(pair, [Statement::Let(next, value), Statement::Set(set, from)]
            if *set == local && from == next && has_form(value))
    })?;
    Some(pair + 1)
}

/// Whether a statement leaves a loop if a condition does not hold, and does nothing else.
fn leaves_unless(statement: &Statement, wanted: LocalId, label: LabelId) -> bool {
    let Statement::If {
        condition,
        then: Block(then),
        otherwise: Block(otherwise),
    } = statement
    else {
        return false;
    };
    let leaves = matches!(otherwise.last(), Some(Statement::Break(left)) if *left == label);
    *condition == wanted && then.is_empty() && leaves
}

/// How many `Break`s and `Continue`s in some code go to a label.
pub(crate) fn jumps_to(statements: &[Statement], label: LabelId) -> usize {
    let mut count = 0;
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        count += usize::from(matches!(statement,
            Statement::Break(other) | Statement::Continue(other) if *other == label));
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    count
}
