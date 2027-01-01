//! Goes through the blocks of a function, and joins what may be joined.

use std::collections::BTreeSet;
use std::mem;

use asterion_mir::{Block, Class, Function, Local, LocalId, Statement, Static};
use asterion_mir::{blocks, change};

use crate::fresh::{self, Into};
use crate::loops::counted::{self, Fixed};
use crate::loops::join::given::Given;
use crate::loops::join::sink;

/// What several rounds of this pass over one function remember.
#[derive(Debug, Default)]
pub(crate) struct Chains {
    /// The arrays of the code that only runs before a panic. They stay as they are.
    pub(super) rare: BTreeSet<LocalId>,
    /// The arrays that went away.
    pub(crate) gone: BTreeSet<LocalId>,
    /// The arrays whose loops became one, also if the array stays.
    pub(crate) merged: BTreeSet<LocalId>,
    /// How many loops became one.
    pub(crate) merges: usize,
}

/// Changes a function, and says whether it did.
pub(crate) fn join(function: &mut Function, chains: &mut Chains, statics: &[Static]) -> bool {
    if !has_array_between_loops(&function.body, statics) {
        return false;
    }
    let mut next_label = fresh::next_label(function);
    let mut locals = function.locals.clone();
    let before = chains.merges;
    let Block(code) = function.body.clone();
    let fixed = Fixed::of(function, statics);
    let mut joiner = Joiner {
        fixed: &fixed,
        into: Into {
            locals: &mut locals,
            next_label: &mut next_label,
        },
        chains,
        given: Given::at_start(function),
    };
    let code = joiner.block(code);
    if chains.merges == before {
        return false;
    }
    function.locals = locals;
    function.body = Block(code);
    true
}

/// Whether a block has an array that begins empty, and at least two loops after that. Most functions have none.
fn has_array_between_loops(Block(statements): &Block, statics: &[Static]) -> bool {
    let first = (0..statements.len())
        .position(|start| counted::empty_array(statements, start, statics).is_some());
    let loops = |statement: &&Statement| {
        matches!(
            statement,
            Statement::Loop(..) | Statement::If { .. } | Statement::Labeled(..)
        )
    };
    first.is_some_and(|first| statements.iter().skip(first).filter(loops).count() > 1)
        || statements.iter().any(|statement| {
            let mut inner = blocks::inner_blocks(statement).into_iter();
            inner.any(|inner| has_array_between_loops(&inner, statics))
        })
}

/// What all blocks of a function share.
pub(super) struct Joiner<'pass> {
    pub(super) fixed: &'pass Fixed<'pass>,
    pub(super) into: Into<'pass>,
    pub(super) chains: &'pass mut Chains,
    /// Which variables have a value where the pass is.
    pub(super) given: Given,
}

impl Joiner<'_> {
    fn block(&mut self, mut code: Vec<Statement>) -> Vec<Statement> {
        let mut output = Vec::new();
        sink::sink(&mut code, self.fixed.statics);
        while let Some(joined) = self.first_region(&code) {
            for statement in joined.before {
                output.push(self.inside(statement));
            }
            self.given.follow(&joined.code);
            output.extend(joined.code);
            code = joined.after;
        }
        for statement in code {
            output.push(self.inside(statement));
        }
        output
    }

    pub(super) fn inside(&mut self, mut statement: Statement) -> Statement {
        let mut before = self.given.clone();
        self.given.follow_one(&statement);
        let after = self.given.clone();
        if matches!(statement, Statement::Loop(..)) {
            before.clone_from(&after);
        }
        for Block(inner) in change::inner_blocks(&mut statement) {
            self.given.clone_from(&before);
            *inner = self.block(mem::take(inner));
        }
        self.given = after;
        statement
    }

    pub(super) fn class(&self, local: LocalId) -> Option<Class> {
        self.local(local).map(|local| local.class)
    }

    fn local(&self, LocalId(local): LocalId) -> Option<&Local> {
        self.into.locals.get(usize::try_from(local).ok()?)
    }
}
