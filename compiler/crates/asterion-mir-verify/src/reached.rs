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
        left: BTreeSet::new(),
        found: Vec::new(),
    };
    walk.block(body, true);
    walk.found
}

struct Walk<'code, 'ends> {
    ends: &'ends Ends,
    /// The number of the next statement.
    next: u32,
    /// The loops and blocks that some `Break` leaves which can run.
    left: BTreeSet<LabelId>,
    found: Vec<(&'code Statement, Place)>,
}

impl<'code> Walk<'code, '_> {
    /// Goes through a block, and says whether the code after it can run.
    fn block(&mut self, Block(statements): &'code Block, mut runs: bool) -> bool {
        // Whether the call before never comes back: only the `Stopped` right after it goes on.
        let mut is_ending = false;
        for statement in statements {
            let place = Place(self.next);
            self.next = self.next.saturating_add(1);
            let is_stopped = matches!(statement, Statement::Stopped { .. });
            runs = runs && (!is_ending || is_stopped);
            if runs {
                self.found.push((statement, place));
            }
            let goes_on = self.statement(statement, runs);
            runs = runs && goes_on && !(is_ending && is_stopped);
            is_ending =
                matches!(statement, Statement::Let(_, value) if self.ends.never_returns(value));
        }
        runs && !is_ending
    }

    /// Whether the code after a statement can run, if the statement does.
    fn statement(&mut self, statement: &'code Statement, runs: bool) -> bool {
        match statement {
            Statement::If {
                then, otherwise, ..
            } => {
                let then = self.block(then, runs);
                self.block(otherwise, runs) || then
            }
            Statement::Switch { cases, .. } => {
                let mut goes_on = cases.is_empty();
                for case in cases {
                    goes_on |= self.block(case, runs);
                }
                goes_on
            }
            Statement::Loop(label, body) => {
                self.block(body, runs);
                self.left.contains(label)
            }
            Statement::Labeled(label, body) => self.block(body, runs) || self.left.contains(label),
            Statement::Stopped { then, .. } => {
                self.block(then, runs);
                true
            }
            Statement::Break(label) => {
                if runs {
                    self.left.insert(*label);
                }
                false
            }
            Statement::Continue(_)
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::Panic(..) => false,
            Statement::Let(..)
            | Statement::Declare(_)
            | Statement::Set(..)
            | Statement::SetGlobal(..)
            | Statement::SetField { .. }
            | Statement::Dup(_)
            | Statement::Drop(_) => true,
        }
    }
}
