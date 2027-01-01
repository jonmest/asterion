//! Counts the elements of an array of which nobody reads more than the length, as in `items.filter(f).len()`: the array
//! is never made. The loop that fills it stays where it is, so this holds also for a loop with effects.
//!
//! Only for numbers: something that is an object can be closed when nobody has it any more, as a file is, and the array
//! keeps it until then. And only if the loop goes through another array, because then this one is not too large
//! (TYP-60).

use std::mem;
use std::slice;

use asterion_abi::NumberType;
use asterion_mir::{Block, Class, Function, Holds, Local, LocalId, Operator, Statement, Value};
use asterion_mir::{blocks, change};

use crate::fresh::Into;
use crate::loops::counted::{self, Fixed, Rounds, START};
use crate::loops::join::{merge, stage};

/// Changes a function, and says whether it did.
pub(crate) fn count(function: &mut Function) -> bool {
    let mut given = blocks::values_given(&function.body).into_iter();
    let is_empty = |value: &Value| {
        matches!(value, Value::Array(elements) if elements.is_empty())
            || matches!(value, Value::ArrayWide { elements, .. } if elements.is_empty())
    };
    if !given.any(|(_, value)| is_empty(value)) {
        return false;
    }
    let Block(mut code) = function.body.clone();
    let mut locals = function.locals.clone();
    let fixed = Fixed::of(function);
    // No code gets a label here.
    let mut next_label = 0;
    let mut counter = Counter {
        fixed: &fixed,
        into: Into {
            locals: &mut locals,
            next_label: &mut next_label,
        },
        has_changed: false,
    };
    counter.block(&mut code);
    let has_changed = counter.has_changed;
    if has_changed {
        function.locals = locals;
        function.body = Block(code);
    }
    has_changed
}

struct Counter<'function> {
    fixed: &'function Fixed<'function>,
    into: Into<'function>,
    has_changed: bool,
}

impl Counter<'_> {
    fn block(&mut self, code: &mut Vec<Statement>) {
        for start in 0..code.len() {
            if let Some(array) = counted::empty_array(code, start)
                && let Some(same) = self.only_measured(code, start, array)
            {
                self.has_changed |= self.counts(code, start, &same).is_some();
            }
        }
        for statement in code {
            for Block(inner) in change::inner_blocks(statement) {
                self.block(inner);
            }
        }
    }

    /// The locals that have an array, if nobody reads more of it than its length.
    fn only_measured(
        &self,
        code: &[Statement],
        start: usize,
        array: LocalId,
    ) -> Option<Vec<LocalId>> {
        let mut after = code.iter().enumerate().skip(start + START);
        let (filling, statement) =
            after.find(|(_, statement)| stage::mentions(slice::from_ref(statement), array) > 0)?;
        let added = stage::added(slice::from_ref(statement), array)?;
        let Rounds::UpTo { end, .. } = counted::counted(statement, self.fixed)?.rounds else {
            return None;
        };
        let is_number = !added.items.is_empty()
            && added
                .items
                .iter()
                .all(|item| self.class(*item) == Some(Class::Number));
        let fits = matches!(self.fixed.value(end), Some(Value::Length(_))) && added.loops == 1;
        let after = code.get(filling + 1..)?;
        let mut same = vec![array];
        let mut lengths = 0;
        for (local, value) in blocks::values_given(&Block(after.to_vec())) {
            if matches!(value, Value::Copy(from) if same.contains(from)) {
                same.push(local);
            } else if matches!(value, Value::Length(from) if same.contains(from)) {
                lengths += 1;
            }
        }
        // The start and the two statements that add name the variable three times.
        let known = 3 + 2 * (same.len() - 1) + lengths;
        let all: usize = same.iter().map(|local| stage::mentions(code, *local)).sum();
        let is_only_first = matches!(code.get(start), Some(Statement::Let(empty, _))
            if stage::mentions(code, *empty) == 2);
        (is_number && fits && is_only_first && all == known).then_some(same)
    }

    fn class(&self, LocalId(local): LocalId) -> Option<Class> {
        let local = self.into.locals.get(usize::try_from(local).ok()?)?;
        Some(local.class)
    }

    /// Puts a number in the place of the array that begins at a position.
    fn counts(&mut self, code: &mut Vec<Statement>, start: usize, same: &[LocalId]) -> Option<()> {
        let [zero, count] = [self.number("zero")?, self.number("count")?];
        let [one, next] = [self.number("one")?, self.number("next")?];
        let array = *same.first()?;
        let counts = [
            Statement::Let(one, Value::Number(1)),
            Statement::Let(
                next,
                Value::Wrapping {
                    operator: Operator::Add,
                    number: NumberType::Usize,
                    left: count,
                    right: one,
                },
            ),
            Statement::Set(count, next),
        ];
        merge::replace_push(code, array, &counts);
        let begins = [
            Statement::Let(zero, Value::Number(0)),
            Statement::Let(count, Value::Copy(zero)),
        ];
        code.splice(start..start + START, begins);
        measure(code, same, count);
        Some(())
    }

    fn number(&mut self, name: &str) -> Option<LocalId> {
        self.into.local(Local {
            name: name.to_owned(),
            class: Class::Number,
            site: None,
            holds: Holds::Value,
        })
    }
}

/// Reads the number where some code read the length of an array.
fn measure(code: &mut Vec<Statement>, same: &[LocalId], count: LocalId) {
    let mut output = Vec::new();
    for mut statement in mem::take(code) {
        if let Statement::Let(local, value) = &mut statement {
            if same.contains(local) {
                continue;
            }
            if matches!(value, Value::Length(from) if same.contains(from)) {
                *value = Value::Copy(count);
            }
        }
        for Block(inner) in change::inner_blocks(&mut statement) {
            measure(inner, same, count);
        }
        output.push(statement);
    }
    *code = output;
}
