//! Translates control flow: branches, loops, blocks that a jump leaves, and stop signals.

use std::mem;

use asterion_abi::PANICKED;
use asterion_mir::{Block as MirBlock, LabelId, LocalId};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{Block, InstBuilder};
use cranelift_frontend::Switch;

use super::translator::{Given, Label, LastCall, Translator};
use crate::debug::NextRound;
use crate::facts;
use crate::problem::{Made, Problem};

impl Translator<'_, '_> {
    /// Runs `then` if the value just before gave a stop signal.
    pub(super) fn stopped(&mut self, value: LocalId, signal: LocalId, then: &MirBlock) -> Made<()> {
        let Some(last) = self.last_call.take() else {
            return Ok(());
        };
        let LastCall { local: call, given } = last;
        let after = self.new_block();
        let (given, stop) = match given {
            Given::Pair { value, signal } => {
                let stopping = self.new_block();
                self.builder.ins().brif(signal, stopping, &[], after, &[]);
                self.builder.set_cold_block(stopping);
                self.builder.switch_to_block(stopping);
                (value, signal)
            }
            Given::Panicked(stopping) => {
                self.builder.ins().jump(after, &[]);
                self.unchecked.retain(|block| *block != stopping);
                self.builder.switch_to_block(stopping);
                let message = self.builder.block_params(stopping).first().copied();
                let message = message.ok_or(Problem::Broken("a panic without its message"))?;
                let signal = self.builder.ins().iconst(I64, PANICKED.cast_signed());
                (message, signal)
            }
        };
        let zero = self.builder.ins().iconst(I64, 0);
        self.set(call, zero)?;
        self.set(value, given)?;
        self.set(signal, stop)?;
        let outside = mem::replace(&mut self.cold, true);
        self.block(then)?;
        self.cold = outside;
        if !self.is_ended() {
            self.builder.ins().jump(after, &[]);
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    pub(super) fn branch(
        &mut self,
        condition: LocalId,
        then: &MirBlock,
        otherwise: &MirBlock,
    ) -> Made<()> {
        match self.safety.of(condition).known() {
            Some(facts::Truth::Holds) => return self.block(then),
            Some(facts::Truth::Fails) => return self.block(otherwise),
            None => {}
        }
        let condition = self.get(condition)?;
        let (yes, no, after) = (self.new_block(), self.new_block(), self.new_block());
        self.builder.ins().brif(condition, yes, &[], no, &[]);
        for (start, code) in [(yes, then), (no, otherwise)] {
            self.arm(start, code)?;
            if !self.is_ended() {
                self.builder.ins().jump(after, &[]);
            }
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    pub(super) fn switch(&mut self, value: LocalId, cases: &[MirBlock]) -> Made<()> {
        let value = self.get(value)?;
        let after = self.new_block();
        let starts: Vec<Block> = cases.iter().map(|_| self.new_block()).collect();
        let Some((last, others)) = starts.split_last() else {
            return Err(Problem::Broken("a switch without cases"));
        };
        let mut switch = Switch::new();
        for (position, start) in others.iter().enumerate() {
            let position = u128::try_from(position).map_err(|_| Problem::TooLarge)?;
            switch.set_entry(position, *start);
        }
        switch.emit(&mut self.builder, value, *last);
        for (start, code) in starts.iter().zip(cases) {
            self.arm(*start, code)?;
            if !self.is_ended() {
                self.builder.ins().jump(after, &[]);
            }
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    pub(super) fn repeat(&mut self, label: LabelId, body: &MirBlock) -> Made<()> {
        let (header, after) = (self.new_block(), self.new_block());
        self.builder.ins().jump(header, &[]);
        self.builder.switch_to_block(header);
        // For a debugger, each further round goes through a block that is in the line of the loop.
        let next = match &mut self.watch {
            Some(watch) => {
                watch.start_loop();
                self.new_block()
            }
            None => header,
        };
        self.labels.push(Label {
            id: label,
            header: next,
            after,
        });
        let outside = mem::replace(&mut self.cold, false);
        self.block(body)?;
        self.cold = outside;
        self.labels.pop();
        if !self.is_ended() {
            self.builder.ins().jump(next, &[]);
        }
        if let Some(watch) = &mut self.watch {
            let NextRound { number, slot } = watch.end_loop();
            self.builder.switch_to_block(next);
            self.builder.set_srcloc(number);
            let zero = self.builder.ins().iconst(I64, 0);
            self.builder.ins().stack_store(zero, slot, 0);
            self.builder.ins().jump(header, &[]);
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    pub(super) fn labeled(&mut self, label: LabelId, body: &MirBlock) -> Made<()> {
        let after = self.new_block();
        self.labels.push(Label {
            id: label,
            header: after,
            after,
        });
        self.block(body)?;
        self.labels.pop();
        if !self.is_ended() {
            self.builder.ins().jump(after, &[]);
        }
        self.builder.switch_to_block(after);
        Ok(())
    }

    pub(super) fn jump_to(&mut self, label: LabelId, jump: Jump) -> Made<()> {
        let found = self.labels.iter().rev().find(|other| other.id == label);
        let found = found.ok_or(Problem::Broken("a label that is not around"))?;
        let target = match jump {
            Jump::Continue => found.header,
            Jump::Break => found.after,
        };
        self.builder.ins().jump(target, &[]);
        Ok(())
    }
}

/// Where a jump to a label goes.
#[derive(Clone, Copy)]
pub(super) enum Jump {
    /// To the start of the loop.
    Continue,
    /// To the code after it.
    Break,
}
