//! Takes blocks and breaks away that code does not need, so that a value stands where it is used.
//!
//! A `match`, a `return` in a function that came to its call, and a failure that is caught all leave a block with a
//! label. Often the code after the break is the end of the block anyway, or only one place comes to the code after
//! the block. Then that code can stand there:
//!
//! ```text
//! declare r                          l1 = field l0.1
//! block '1 {                         if l2 {
//!   if l2 { set r = l1; break '1 }     ..
//!   ..                               }
//! }
//! ```
//!
//! No code is there twice after this, but for a few statements that end a block.

use std::collections::BTreeMap;
use std::mem;
use std::vec::IntoIter;

use asterion_mir::change;
use asterion_mir::{Block, Function, LabelId, Statement};

use crate::fresh::{self, Into};

/// How deep blocks may get because the code after one goes into a branch of it.
const DEPTH: usize = 16;

/// How many statements the code after a block can have to come to more than one place.
const SMALL: usize = 8;

/// How many places such code can come to.
const PLACES: usize = 4;

/// Changes a function, and says whether it did.
pub(crate) fn tidy(function: &mut Function) -> bool {
    let mut next_label = fresh::next_label(function);
    let body = mem::take(&mut function.body);
    let mut tidy = Tidy {
        into: Into {
            locals: &mut function.locals,
            next_label: &mut next_label,
        },
        breaks: BTreeMap::new(),
        continues: BTreeMap::new(),
        depth: 0,
        has_changed: false,
    };
    let Block(statements) = body;
    let body = tidy.statements(statements);
    let has_changed = tidy.has_changed;
    function.body = Block(body);
    has_changed
}

struct Tidy<'function> {
    into: Into<'function>,
    /// How many `Break`s leave each label.
    breaks: BTreeMap<LabelId, usize>,
    continues: BTreeMap<LabelId, usize>,
    depth: usize,
    has_changed: bool,
}

impl Tidy<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        self.depth += 1;
        let statements = self.statements(statements);
        self.depth -= 1;
        Block(statements)
    }

    fn statements(&mut self, statements: Vec<Statement>) -> Vec<Statement> {
        let mut output: Vec<Statement> = Vec::new();
        let mut left = statements.into_iter();
        while let Some(mut statement) = left.next() {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            let goes_round = matches!(&statement, Statement::Loop(label, Block(body))
                if count(&self.continues, *label) > 0 || falls(body));
            if !goes_round
                && let Statement::Labeled(label, body) | Statement::Loop(label, body) = statement
            {
                self.labeled(label, body, &mut left, &mut output);
            } else {
                self.other(statement, &mut output);
            }
            if output.last().is_some_and(|last| !can_fall(last)) {
                self.has_changed |= left.len() > 0;
                break;
            }
        }
        output
    }

    /// A statement that stays where it is.
    fn other(&mut self, statement: Statement, output: &mut Vec<Statement>) {
        if let Statement::If {
            then: Block(then),
            otherwise: Block(otherwise),
            ..
        } = &statement
            && then.is_empty()
            && otherwise.is_empty()
        {
            self.has_changed = true;
            return;
        }
        if let Statement::Break(label) = &statement {
            *self.breaks.entry(*label).or_insert(0) += 1;
        }
        if let Statement::Continue(label) = &statement {
            *self.continues.entry(*label).or_insert(0) += 1;
        }
        output.push(statement);
    }

    /// A block with a label, without the label if it does not need it. `left` is the code after it.
    fn labeled(
        &mut self,
        label: LabelId,
        Block(mut body): Block,
        left: &mut IntoIter<Statement>,
        output: &mut Vec<Statement>,
    ) {
        let mut breaks = count(&self.breaks, label);
        if breaks > 0 {
            nest(&mut body, label, self.depth);
            let ends = drop_last_breaks(&mut body, label);
            self.has_changed |= ends > 0;
            breaks -= ends.min(breaks);
        }
        self.breaks.insert(label, breaks);
        if breaks == 0 {
            self.has_changed = true;
            output.append(&mut body);
            return;
        }
        if falls(&body) || breaks > PLACES || self.depth > DEPTH {
            output.push(Statement::Labeled(label, Block(body)));
            return;
        }
        // Only the breaks come to the code after the block.
        let rest = self.statements(left.collect());
        let is_small = breaks == 1 || fresh::size(&rest, SMALL) <= SMALL;
        if !is_small || falls(&rest) {
            output.push(Statement::Labeled(label, Block(body)));
            output.extend(rest);
            return;
        }
        self.has_changed = true;
        self.breaks.remove(&label);
        self.put_at_breaks(&mut body, label, &rest, breaks);
        output.append(&mut body);
    }

    /// Puts code in the place of each `Break` of a label. Every place but the first gets a copy of it.
    fn put_at_breaks(
        &mut self,
        body: &mut Vec<Statement>,
        label: LabelId,
        code: &[Statement],
        mut places: usize,
    ) {
        let mut left: Vec<&mut Vec<Statement>> = vec![body];
        while let Some(statements) = left.pop() {
            if matches!(statements.last(), Some(Statement::Break(other)) if *other == label) {
                statements.pop();
                places = places.saturating_sub(1);
                if places == 0 {
                    statements.extend(code.iter().cloned());
                } else {
                    statements.extend(self.copy(code));
                }
                // The code has no break of this label.
                let inner = statements.len().saturating_sub(code.len());
                let before = statements.iter_mut().take(inner);
                left.extend(before.flat_map(blocks_in));
                continue;
            }
            left.extend(statements.iter_mut().flat_map(blocks_in));
        }
    }

    fn copy(&mut self, code: &[Statement]) -> Vec<Statement> {
        let defined = fresh::defined_in(code);
        for label in &defined.left {
            if !defined.labels.contains(label) {
                *self.breaks.entry(*label).or_insert(0) += 1;
            }
        }
        fresh::copy(code, &mut self.into)
    }
}

fn count(counts: &BTreeMap<LabelId, usize>, label: LabelId) -> usize {
    counts.get(&label).copied().unwrap_or(0)
}

fn blocks_in(statement: &mut Statement) -> Vec<&mut Vec<Statement>> {
    let inner = change::inner_blocks(statement);
    inner.into_iter().map(|Block(inner)| inner).collect()
}

/// Whether the code after some statements can be reached from them.
pub(crate) fn falls(statements: &[Statement]) -> bool {
    statements.last().is_none_or(can_fall)
}

/// Whether the statement after one can be reached. A block with a label that is still there has a `Break`.
fn can_fall(statement: &Statement) -> bool {
    match statement {
        Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Unwind { .. }
        | Statement::Panic(..) => false,
        Statement::If {
            then, otherwise, ..
        } => falls(&then.0) || falls(&otherwise.0),
        Statement::Switch { cases, .. } => cases.iter().any(|case| falls(&case.0)),
        Statement::Let(..)
        | Statement::Declare(_)
        | Statement::Set(..)
        | Statement::SetGlobal(..)
        | Statement::Further(_)
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Stopped { .. }
        | Statement::SetField { .. }
        | Statement::TrySet { .. }
        | Statement::TryPush { .. }
        | Statement::Dup(_)
        | Statement::Drop(_) => true,
    }
}

/// Moves the code after an `if` or a `switch` into the only branch that goes on, if another branch leaves the block
/// `label` there: then its `Break` is at the end.
fn nest(statements: &mut Vec<Statement>, label: LabelId, depth: usize) {
    if depth > DEPTH {
        return;
    }
    for at in 0..statements.len().saturating_sub(1) {
        let Some(statement) = statements.get_mut(at) else {
            return;
        };
        if !matches!(statement, Statement::If { .. } | Statement::Switch { .. }) {
            continue;
        }
        let mut open = 0;
        let mut leaves = false;
        for inner in blocks_in(statement) {
            open += usize::from(falls(inner));
            leaves |= fresh::defined_in(inner).left.contains(&label);
        }
        if open != 1 || !leaves {
            continue;
        }
        let rest = statements.split_off(at + 1);
        let blocks = statements.last_mut().map(blocks_in).unwrap_or_default();
        for inner in blocks {
            if falls(inner) {
                inner.extend(rest);
                nest(inner, label, depth + 1);
                return;
            }
        }
        return;
    }
}

/// Takes out each `Break` of a label after which the block with the label ends anyway. Gives back how many.
fn drop_last_breaks(statements: &mut Vec<Statement>, label: LabelId) -> usize {
    match statements.last_mut() {
        Some(Statement::Break(other)) if *other == label => {
            statements.pop();
            1
        }
        Some(last @ (Statement::If { .. } | Statement::Switch { .. } | Statement::Labeled(..))) => {
            let inner = blocks_in(last).into_iter();
            inner.map(|inner| drop_last_breaks(inner, label)).sum()
        }
        _ => 0,
    }
}
