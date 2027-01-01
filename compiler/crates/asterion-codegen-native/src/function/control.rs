//! Translates control flow: branches, loops, blocks that a jump leaves, and stop signals.

use std::mem;

use asterion_abi::PANICKED;
use asterion_mir::{Block as MirBlock, LabelId, LocalId, Statement};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{Block, InstBuilder, Value};
use cranelift_frontend::Switch;

use super::exits;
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
        // A debugger shows the locals of each place, so there each check has its own way out.
        if self.watch.is_none()
            && let Some(dropped) = exits::dropped(then)
        {
            self.stopped_shared(given, dropped);
            return Ok(());
        }
        let after = self.new_block();
        let (given, stop) = match given {
            Given::Pair { value, signal } => {
                let stopping = self.new_block();
                self.builder.ins().brif(signal, stopping, &[], after, &[]);
                self.builder.set_cold_block(stopping);
                self.enter(stopping);
                (value, signal)
            }
            Given::Panicked(stopping) => {
                self.builder.ins().jump(after, &[]);
                self.unchecked.retain(|block| *block != stopping);
                self.enter(stopping);
                self.panicked_stop(stopping)?
            }
        };
        self.set_stopped(call)?;
        self.set(value, given)?;
        self.set(signal, stop)?;
        let outside = mem::replace(&mut self.cold, true);
        self.block(then)?;
        self.cold = outside;
        if !self.is_ended() {
            self.builder.ins().jump(after, &[]);
        }
        self.enter(after);
        Ok(())
    }

    /// `stopped` for a check that only lets go of locals and leaves the function.
    fn stopped_shared(&mut self, given: Given, dropped: Vec<LocalId>) {
        let exit = self.exit(dropped);
        match given {
            Given::Pair { value, signal } => {
                let after = self.new_block();
                let stop = [value.into(), signal.into()];
                self.builder.ins().brif(signal, exit, &stop, after, &[]);
                self.enter(after);
            }
            Given::Panicked(stopping) => {
                self.unchecked.retain(|block| *block != stopping);
                self.exits.panic_leaves(stopping, exit);
            }
        }
    }

    /// The message of a panic whose block runs, and its stop signal.
    pub(super) fn panicked_stop(&mut self, stopping: Block) -> Made<(Value, Value)> {
        let message = self.builder.block_params(stopping).first().copied();
        let message = message.ok_or(Problem::Broken("a panic without its message"))?;
        let signal = self.builder.ins().iconst(I64, PANICKED.cast_signed());
        Ok((message, signal))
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
        if let Some(truth) = self.known_condition(condition) {
            return match truth {
                facts::Truth::Holds => self.block(then),
                facts::Truth::Fails => self.block(otherwise),
            };
        }
        let local = condition;
        let condition = self.condition_of(local)?;
        let (yes, no, after) = (self.new_block(), self.new_block(), self.new_block());
        let reverse = leaves(otherwise);
        let flag = self.condition_flag(local, &condition, reverse)?;
        if reverse {
            // Cranelift 0.132 visits the second block of a branch before the first one, and once it was outside of a
            // loop, it takes nothing out of that loop any more. So the way out comes first (decision 0121).
            self.builder.ins().brif(flag, no, &[], yes, &[]);
        } else {
            self.builder.ins().brif(flag, yes, &[], no, &[]);
        }
        for (start, code) in [(yes, then), (no, otherwise)] {
            self.arm(start, code)?;
            if !self.is_ended() {
                self.builder.ins().jump(after, &[]);
            }
        }
        self.enter(after);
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
        self.enter(after);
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
            self.enter(next);
            self.builder.set_srcloc(number);
            let zero = self.builder.ins().iconst(I64, 0);
            self.builder.ins().stack_store(zero, slot, 0);
            self.builder.ins().jump(header, &[]);
        }
        self.builder.seal_block(header);
        self.enter(after);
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
        self.enter(after);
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

/// Whether code ends with a jump out of a loop, a block around it, or the function.
fn leaves(MirBlock(statements): &MirBlock) -> bool {
    matches!(
        statements.last(),
        Some(
            Statement::Break(_)
                | Statement::Return(_)
                | Statement::Unwind { .. }
                | Statement::Panic(..)
        )
    )
}

/// Where a jump to a label goes.
#[derive(Clone, Copy)]
pub(super) enum Jump {
    /// To the start of the loop.
    Continue,
    /// To the code after it.
    Break,
}
