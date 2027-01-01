//! Makes an object only where it is used: if only one branch does, there.
//!
//! ```text
//! triple = new {a, b, c}               if fits {
//! if fits {                              triple = new {a, b, c}
//!   call found(triple)          =>       call found(triple)
//! }                                    }
//! ```
//!
//! Making an object cannot fail and changes nothing, so nobody sees whether it happened. But an object keeps its parts:
//! between its old place and the new one, they would have one owner less. So it passes only what cannot tell:
//!
//! - A part that is an object passes no code of the program or of another task, and nothing that changes an object in
//!   its place because nobody else has it. An owner that the function has only for this part can live until the new
//!   place, but nothing runs in between that could see it: what holds a file or a connection lets go of it no later.
//! - An object of numbers alone passes everything but another value for one of them.
//!
//! It never goes into a loop, where it would be made in each round, and never out of the block of its parts.

use std::mem;

use asterion_mir::ownership;
use asterion_mir::{Block, Class, Function, Holds, Local, LocalId, Statement, Value};
use asterion_mir::{blocks, change};

use crate::uses::Uses;

/// Changes a function, and says whether it did.
pub(crate) fn make_later(function: &mut Function) -> bool {
    let mut maker = Maker {
        uses: Uses::of(function),
        locals: &function.locals,
        has_changed: false,
    };
    let body = mem::take(&mut function.body);
    function.body = maker.block(body);
    maker.has_changed
}

struct Maker<'function> {
    uses: Uses,
    locals: &'function [Local],
    has_changed: bool,
}

/// One block inside of the statement at a position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Place {
    at: usize,
    block: usize,
}

impl Maker<'_> {
    /// Goes from the last statement to the first, so that the parts of an object that moved can follow it.
    fn block(&mut self, Block(mut statements): Block) -> Block {
        for at in (0..statements.len()).rev() {
            let Some(place) = self.place(&statements, at) else {
                continue;
            };
            let made = statements.remove(at);
            let statement = statements.get_mut(place.at.saturating_sub(1));
            let inner = statement.map(change::inner_blocks);
            let block = inner.and_then(|inner| inner.into_iter().nth(place.block));
            if let Some(Block(inner)) = block {
                inner.insert(0, made);
                self.has_changed = true;
            }
        }
        for statement in &mut statements {
            for inner in change::inner_blocks(statement) {
                *inner = self.block(mem::take(inner));
            }
        }
        Block(statements)
    }

    /// Where the object that the statement at `at` makes can be made instead.
    fn place(&self, statements: &[Statement], at: usize) -> Option<Place> {
        let Statement::Let(local, value) = statements.get(at)? else {
            return None;
        };
        let parts = parts_of(value)?;
        if !self.uses.is_fixed(*local) || self.local(*local)?.holds == Holds::Cell {
            return None;
        }
        let place = only_place(statements, at.checked_add(1)?, *local)?;
        let passed = statements.get(at.checked_add(1)?..place.at)?;
        let is_free = passed.iter().all(|passed| self.passes(parts, passed));
        is_free.then_some(place)
    }

    /// Whether an object with these parts can be made after a statement as well as before it.
    fn passes(&self, parts: &[LocalId], statement: &Statement) -> bool {
        if let Statement::Set(local, _) | Statement::Declare(local) = statement
            && parts.contains(local)
        {
            return false;
        }
        let has_objects = parts.iter().any(|part| {
            self.local(*part)
                .is_none_or(|part| part.class != Class::Number || part.holds != Holds::Value)
        });
        if has_objects && !is_quiet(statement) {
            return false;
        }
        let mut inner = blocks::inner_blocks(statement).into_iter();
        inner.all(|Block(inner)| inner.iter().all(|inside| self.passes(parts, inside)))
    }

    fn local(&self, LocalId(local): LocalId) -> Option<&Local> {
        self.locals.get(usize::try_from(local).ok()?)
    }
}

/// The parts of a new object.
fn parts_of(value: &Value) -> Option<&[LocalId]> {
    if let Value::New { fields: parts, .. } | Value::Closure(_, parts) | Value::Array(parts) = value
    {
        Some(parts)
    } else {
        None
    }
}

/// Whether nothing runs in a statement that could see or change an object, not counting the blocks in it.
fn is_quiet(statement: &Statement) -> bool {
    match statement {
        Statement::Let(_, value) => {
            !ownership::runs_code(value) && ownership::changes_argument(value).is_none()
        }
        Statement::SetGlobal(..)
        | Statement::SetField { .. }
        | Statement::TrySet { .. }
        | Statement::TryPush { .. } => false,
        Statement::Declare(_)
        | Statement::Set(..)
        | Statement::If { .. }
        | Statement::Switch { .. }
        | Statement::Loop(..)
        | Statement::Labeled(..)
        | Statement::Break(_)
        | Statement::Continue(_)
        | Statement::Return(_)
        | Statement::Further(_)
        | Statement::Stopped { .. }
        | Statement::Unwind { .. }
        | Statement::Panic(..)
        | Statement::Dup(_)
        | Statement::Drop(_) => true,
    }
}

/// The one block after `from` that uses a local, if there is only one and it is in no loop.
fn only_place(statements: &[Statement], from: usize, local: LocalId) -> Option<Place> {
    let mut found = None;
    for (at, statement) in statements.iter().enumerate().skip(from) {
        if blocks::locals_of(statement).contains(&local) {
            return None;
        }
        for (block, inner) in blocks::inner_blocks(statement).into_iter().enumerate() {
            if !names(inner, local) {
                continue;
            }
            if found.is_some() || matches!(statement, Statement::Loop(..)) {
                return None;
            }
            found = Some(Place { at, block });
        }
    }
    found
}

fn names(Block(statements): &Block, local: LocalId) -> bool {
    let mut left: Vec<&Statement> = statements.iter().collect();
    while let Some(statement) = left.pop() {
        if blocks::locals_of(statement).contains(&local) {
            return true;
        }
        for Block(inner) in blocks::inner_blocks(statement) {
            left.extend(inner);
        }
    }
    false
}
