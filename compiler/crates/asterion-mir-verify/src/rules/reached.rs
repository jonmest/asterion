//! The statements of a function that can run, with their numbers.
//!
//! The lowering gives a value also where the code never comes: after a loop that only a `return` leaves, a variable gets
//! zero, whatever it holds. What is there does no harm, so the checks of numbers leave it alone.

use std::collections::BTreeSet;

use asterion_mir::ends::Ends;
use asterion_mir::{Block, LabelId, Statement};

use crate::mistake::Place;

/// The statements that can run, in their order.
pub(crate) fn statements<'code>(body: &'code Block, ends: &Ends) -> Vec<(&'code Statement, Place)> {
    let mut walk = Walk {
        ends,
        next: 0,
        runs: true,
        left: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.block(body);
    walk.found
}

struct Walk<'code, 'ends> {
    ends: &'ends Ends,
    /// The number of the next statement.
    next: u32,
    /// Whether the next statement can run.
    runs: bool,
    /// The loops and blocks that some `Break` leaves which can run.
    left: BTreeSet<LabelId>,
    found: Vec<(&'code Statement, Place)>,
}

impl<'code> Walk<'code, '_> {
    /// Goes through a block. After it, `runs` says whether its end is reached.
    fn block(&mut self, Block(statements): &'code Block) {
        // Whether the call before never comes back: only the `Stopped` right after it goes on.
        let mut is_ending = false;
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            let is_stopped = matches!(statement, Statement::Stopped { .. });
            self.runs &= !is_ending || is_stopped;
            if self.runs {
                self.found.push((statement, place));
            }
            self.statement(statement);
            self.runs &= !(is_ending && is_stopped);
            is_ending =
                matches!(statement, Statement::Let(_, value) if self.ends.never_returns(value));
        }
        self.runs &= !is_ending;
    }

    /// Goes through the blocks in a statement. After it, `runs` says whether the next statement can run.
    fn statement(&mut self, statement: &'code Statement) {
        let runs = self.runs;
        match statement {
            Statement::If {
                then, otherwise, ..
            } => self.one_of([then, otherwise]),
            Statement::Switch { cases, .. } => {
                if !cases.is_empty() {
                    self.one_of(cases);
                }
            }
            Statement::Loop(label, body) => {
                self.block(body);
                self.runs = self.left.contains(label);
            }
            Statement::Labeled(label, body) => {
                self.block(body);
                self.runs |= self.left.contains(label);
            }
            Statement::Stopped { then, .. } => {
                self.block(then);
                self.runs = runs;
            }
            Statement::Break(label) => {
                if runs {
                    self.left.insert(*label);
                }
                self.runs = false;
            }
            Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..) => self.runs = false,
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => {}
        }
    }

    /// Goes through blocks of which one runs.
    fn one_of(&mut self, blocks: impl IntoIterator<Item = &'code Block>) {
        let runs = self.runs;
        let mut goes_on = false;
        for block in blocks {
            self.runs = runs;
            self.block(block);
            goes_on |= self.runs;
        }
        self.runs = goes_on;
    }
}
