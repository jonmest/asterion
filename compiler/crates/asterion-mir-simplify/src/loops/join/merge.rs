//! Puts the code of the loop that reads an array to where the other loop adds an element.

use std::collections::BTreeMap;
use std::mem;
use std::slice;

use asterion_mir::change;
use asterion_mir::{Block, LabelId, LocalId, Statement, Value};

use crate::fresh::{self, Into};
use crate::loops::counted;
use crate::loops::join::scan;
use crate::loops::join::stage::{self, Reader};

/// What comes to the place where an element is added.
pub(super) struct Round {
    /// The code for one element.
    code: Vec<Statement>,
    /// What the loop does after the last element, before the code after it.
    end: Vec<Statement>,
    label: LabelId,
    /// Whether an element can end the loop.
    leaves: bool,
}

/// The code of a loop for one element, which is in the local `item`.
pub(super) fn round(
    reading: Statement,
    reader: &Reader,
    items: &[LocalId],
    into: &mut Into<'_>,
) -> Option<Round> {
    let Statement::Loop(label, Block(body)) = reading else {
        return None;
    };
    let mut body = body.into_iter();
    let (_, test) = (body.next()?, body.next()?);
    let Statement::If {
        otherwise: Block(mut end),
        ..
    } = test
    else {
        return None;
    };
    end.pop();
    let mut code: Vec<Statement> = body.collect();
    if !reader.counting.is_empty() {
        let counts = reader.counted.goes_on - 2;
        // The next number, and the variable that gets it.
        code.drain(counts - 1..=counts);
        code.retain(|statement| {
            !matches!(statement, Statement::Let(local, _) if reader.counting.contains(local))
        });
    }
    give_item(&mut code, &reader.items, items)?;
    let next = into.label();
    let goes_on = leave_instead(&mut code, label, next);
    if goes_on {
        code = vec![Statement::Labeled(next, Block(code))];
    }
    Some(Round {
        leaves: counted::jumps_to(&code, label) > 0,
        code,
        end,
        label,
    })
}

/// Gives the locals that got a word of an element of the array that word of the new element.
fn give_item(
    statements: &mut [Statement],
    items: &BTreeMap<LocalId, usize>,
    added: &[LocalId],
) -> Option<()> {
    for statement in statements {
        if let Statement::Let(local, value) = statement
            && let Some(word) = items.get(local)
        {
            *value = Value::Copy(*added.get(*word)?);
        }
        for Block(inner) in change::inner_blocks(statement) {
            give_item(inner, items, added)?;
        }
    }
    Some(())
}

/// Lets each `continue` of a loop leave a block instead. Gives back whether there was one.
fn leave_instead(statements: &mut [Statement], label: LabelId, next: LabelId) -> bool {
    let mut found = false;
    for statement in statements {
        if matches!(statement, Statement::Continue(other) if *other == label) {
            *statement = Statement::Break(next);
            found = true;
        }
        for Block(inner) in change::inner_blocks(statement) {
            found |= leave_instead(inner, label, next);
        }
    }
    found
}

impl Round {
    /// Puts statements before the code for each element.
    pub(super) fn first(&mut self, statements: Vec<Statement>) {
        self.code.splice(0..0, statements);
    }

    /// Lets the rest of the first loop run before each way out of the second one, because it could panic. `filling` is
    /// the first loop, with `instead` in the place of the array. `None` if that would be too much code.
    pub(super) fn finish_first(&mut self, filling: &Statement, into: &mut Into<'_>) -> Option<()> {
        let mut around = Vec::new();
        let code = mem::take(&mut self.code);
        let mut places = MOST_PLACES;
        self.code = before_leaving(code, filling, &mut around, &mut places, into)?;
        Some(())
    }

    /// The first loop, with the code of the second one in it. `array` is what it fills.
    pub(super) fn put_into(self, filling: Statement, array: LocalId, kept: bool) -> Statement {
        let mut merged = vec![filling];
        if kept {
            insert_after_push(&mut merged, array, &self.code);
        } else {
            replace_push(&mut merged, array, &self.code);
        }
        if !self.leaves && self.end.is_empty() {
            return merged
                .pop()
                .unwrap_or(Statement::Labeled(self.label, Block::default()));
        }
        merged.extend(self.end);
        Statement::Labeled(self.label, Block(merged))
    }
}

/// How many ways out of a loop can get a copy of the other one.
const MOST_PLACES: usize = 3;

fn before_leaving(
    statements: Vec<Statement>,
    rest: &Statement,
    around: &mut Vec<LabelId>,
    places: &mut usize,
    into: &mut Into<'_>,
) -> Option<Vec<Statement>> {
    if scan::always_fails(&statements) {
        return Some(statements);
    }
    let mut output = Vec::new();
    for mut statement in statements {
        let leaves = if let Statement::Break(label) | Statement::Continue(label) = &statement {
            !around.contains(label)
        } else {
            matches!(statement, Statement::Return(_) | Statement::Unwind { .. })
        };
        if leaves {
            *places = places.checked_sub(1)?;
            output.extend(fresh::copy(slice::from_ref(rest), into));
        }
        let label = if let Statement::Loop(label, _) | Statement::Labeled(label, _) = &statement {
            Some(*label)
        } else {
            None
        };
        around.extend(label);
        // What runs after a failure leaves too, but then nothing goes on.
        if !matches!(statement, Statement::Stopped { .. }) {
            for Block(inner) in change::inner_blocks(&mut statement) {
                *inner = before_leaving(mem::take(inner), rest, around, places, into)?;
            }
        }
        if label.is_some() {
            around.pop();
        }
        output.push(statement);
    }
    Some(output)
}

/// Puts code in the place of the two statements that add an element to an array.
pub(super) fn replace_push(statements: &mut Vec<Statement>, array: LocalId, code: &[Statement]) {
    if let Some(place) = push_at(statements, array) {
        statements.splice(place..place + 2, code.iter().cloned());
        return;
    }
    for statement in statements {
        for Block(inner) in change::inner_blocks(statement) {
            replace_push(inner, array, code);
        }
    }
}

/// Puts code after the two statements that add an element to an array.
fn insert_after_push(statements: &mut Vec<Statement>, array: LocalId, code: &[Statement]) {
    if let Some(place) = push_at(statements, array) {
        statements.splice(place + 2..place + 2, code.iter().cloned());
        return;
    }
    for statement in statements {
        for Block(inner) in change::inner_blocks(statement) {
            insert_after_push(inner, array, code);
        }
    }
}

/// Where in a block, or in a block inside of it, two statements add an element to an array.
fn push_at(statements: &[Statement], array: LocalId) -> Option<usize> {
    (0..statements.len()).find(|at| stage::pushed(statements.get(*at..*at + 2), array).is_some())
}
