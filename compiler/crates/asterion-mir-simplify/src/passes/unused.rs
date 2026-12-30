//! Takes out what computes a value that nobody reads, if computing it changes nothing and cannot fail.

use std::mem;

use asterion_mir::ownership;
use asterion_mir::{Block, Class, Function, LocalId, Statement};
use asterion_mir::{blocks, change};

use crate::uses::Uses;

/// Changes a function, and says whether it did.
pub(crate) fn remove(function: &mut Function) -> bool {
    let uses = Uses::of(function);
    let reads = (0..function.locals.len()).map(|at| {
        let local = u32::try_from(at).map(LocalId);
        local.map_or(0, |local| uses.of_local(local).reads)
    });
    let mut remover = Remover {
        reads: reads.collect(),
        counted: (function.locals.iter())
            .map(|local| local.class.is_counted())
            .collect(),
        has_changed: false,
    };
    // The word with the bits of a type parameter is read wherever a count of a value of that type changes.
    for local in &function.locals {
        if let Class::Unknown { types, .. } = local.class {
            remover.change(types, |reads| *reads += 1);
        }
    }
    let body = mem::take(&mut function.body);
    function.body = remover.block(body);
    remover.has_changed
}

struct Remover {
    /// How often something reads each local.
    reads: Vec<u32>,
    counted: Vec<bool>,
    has_changed: bool,
}

impl Remover {
    /// Goes through the statements from the last one to the first, so that what only a removed one read goes too.
    fn block(&mut self, Block(statements): Block) -> Block {
        let mut output = Vec::new();
        for mut statement in statements.into_iter().rev() {
            for inner in change::inner_blocks(&mut statement) {
                *inner = self.block(mem::take(inner));
            }
            if self.is_unused(&statement) {
                self.has_changed = true;
                let read = if let Statement::Let(_, value) = &statement {
                    blocks::locals_read(value)
                } else {
                    blocks::locals_of(&statement)
                };
                for local in read {
                    self.change(local, |reads| *reads = reads.saturating_sub(1));
                }
                continue;
            }
            output.push(statement);
        }
        output.reverse();
        Block(output)
    }

    fn is_unused(&self, statement: &Statement) -> bool {
        if let Statement::Let(local, value) = statement {
            return !self.is_read(*local) && ownership::is_pure(value);
        }
        if let Statement::Set(local, value) = statement {
            // A value without counts can stand for a reference, which somebody has to let go of.
            let is_reference = !self.is_counted(*value) && self.is_counted(*local);
            return !self.is_read(*local) && !is_reference;
        }
        matches!(statement, Statement::Declare(local) if !self.is_read(*local))
    }

    fn change(&mut self, LocalId(local): LocalId, change: impl FnOnce(&mut u32)) {
        let position = usize::try_from(local).ok();
        if let Some(reads) = position.and_then(|position| self.reads.get_mut(position)) {
            change(reads);
        }
    }

    fn is_read(&self, LocalId(local): LocalId) -> bool {
        let position = usize::try_from(local).ok();
        let reads = position.and_then(|position| self.reads.get(position));
        reads.is_none_or(|reads| *reads > 0)
    }

    fn is_counted(&self, LocalId(local): LocalId) -> bool {
        let position = usize::try_from(local).ok();
        let found = position.and_then(|position| self.counted.get(position));
        found.is_some_and(|is_counted| *is_counted)
    }
}
