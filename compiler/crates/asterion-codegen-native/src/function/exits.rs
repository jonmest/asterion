//! The ways out of a function for a stop signal that only let go of what the function owns. Most
//! checks after a call have such a way out, and in a program with tests or with requests nearly
//! every call has a check. So the checks share them: there is one block for each list of locals that
//! are let go of, which lets go of the first one and then goes to the block for the rest.

use std::collections::BTreeMap;
use std::mem;

use asterion_mir::{Block as MirBlock, LocalId, Statement};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{Block, InstBuilder, SourceLoc, Value};

use super::translator::Translator;
use crate::problem::{Made, Problem};

/// The shared ways out of a function.
#[derive(Default)]
pub(crate) struct Exits {
    /// The block for each list of locals. It gets a value and a stop signal.
    blocks: BTreeMap<Vec<LocalId>, Block>,
    /// The lists whose blocks have no code yet.
    empty: Vec<Vec<LocalId>>,
    /// The blocks of panics that have no code yet, and the way out that each takes.
    panics: Vec<(Block, Block)>,
}

impl Exits {
    /// Has the block of the panics of a value go to a way out, once the rest is translated.
    pub(super) fn panic_leaves(&mut self, stopping: Block, exit: Block) {
        self.panics.push((stopping, exit));
    }
}

/// The locals that the code after a stop lets go of, if it does only that and then leaves the
/// function. Such code leaves with the stop that it came for: a check has no other one.
pub(super) fn dropped(MirBlock(then): &MirBlock) -> Option<Vec<LocalId>> {
    let (Statement::Unwind { .. }, before) = then.split_last()? else {
        return None;
    };
    let dropped = before.iter().map(|statement| {
        if let Statement::Drop(local) = statement {
            Some(*local)
        } else {
            None
        }
    });
    dropped.collect()
}

impl Translator<'_, '_> {
    /// The block that lets go of these locals and leaves the function with the value and the stop
    /// signal that it gets.
    pub(super) fn exit(&mut self, dropped: Vec<LocalId>) -> Block {
        if let Some(block) = self.exits.blocks.get(&dropped) {
            return *block;
        }
        let block = self.new_block();
        self.builder.append_block_param(block, I64);
        self.builder.append_block_param(block, I64);
        self.builder.set_cold_block(block);
        self.exits.blocks.insert(dropped.clone(), block);
        self.exits.empty.push(dropped);
        block
    }

    /// Writes the code of the shared ways out, once the rest of the function is translated.
    pub(super) fn write_exits(&mut self) -> Made<()> {
        self.cold = true;
        self.builder.set_srcloc(SourceLoc::default());
        for (stopping, exit) in mem::take(&mut self.exits.panics) {
            self.enter(stopping);
            let (message, signal) = self.panicked_stop(stopping)?;
            let stop = [message.into(), signal.into()];
            self.builder.ins().jump(exit, &stop);
        }
        while let Some(dropped) = self.exits.empty.pop() {
            let block = self.exit(dropped.clone());
            // Other ways out may still go to it.
            self.builder.switch_to_block(block);
            let stop: Vec<Value> = self.builder.block_params(block).to_vec();
            let [value, signal] = stop[..] else {
                return Err(Problem::Broken("a way out without a stop"));
            };
            if let Some((first, rest)) = dropped.split_first() {
                self.drop_local(*first)?;
                let next = self.exit(rest.to_vec());
                let stop = [value.into(), signal.into()];
                self.builder.ins().jump(next, &stop);
            } else {
                self.builder.ins().return_(&[value, signal]);
            }
        }
        Ok(())
    }
}
