//! The usual path of an operation on a cell when one task has it: a plain read or write of its
//! field and the counts of the value, without a call of the runtime library. A cell that tasks
//! share, or an object that is static, still goes to the runtime library.

use asterion_abi::{COUNT, FIELDS, RuntimeFunction};
use asterion_mir::LocalId;
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{I32, I64};
use cranelift_codegen::ir::{Block, InstBuilder, Value};

use crate::function::{self, Translator};
use crate::problem::{Made, Problem};

impl Translator<'_, '_> {
    /// An operation on a cell in place when it is not shared, or `None` for the call of the
    /// runtime library. The code that is rarely run and a program for a debugger keep the call.
    pub(crate) fn cell_value(
        &mut self,
        local: LocalId,
        function: RuntimeFunction,
        arguments: &[LocalId],
    ) -> Made<Option<Value>> {
        if self.cold || self.is_watched() {
            return Ok(None);
        }
        match (function, arguments) {
            (RuntimeFunction::CellRead, [cell]) => self.read_cell(local, *cell).map(Some),
            (RuntimeFunction::CellSwap, [cell, value]) => self.swap_cell(*cell, *value).map(Some),
            (RuntimeFunction::CellReplace, [cell, before, after]) => {
                self.replace_cell(*cell, *before, *after).map(Some)
            }
            _ => Ok(None),
        }
    }

    /// Reads the field of a cell, which is field 0.
    fn cell_field(&mut self, cell: Value) -> Value {
        self.builder
            .ins()
            .load(I64, function::trusted(), cell, FIELDS)
    }

    /// Whether `cell` has one task that owns it, and is not static or shared.
    fn cell_is_owned(&mut self, cell: Value) -> Value {
        let count = self
            .builder
            .ins()
            .load(I32, function::trusted(), cell, COUNT);
        self.builder
            .ins()
            .icmp_imm(IntCC::SignedGreaterThan, count, 0)
    }

    /// The value that is in a cell now, with a reference of its own.
    fn read_cell(&mut self, local: LocalId, cell: LocalId) -> Made<Value> {
        let cell = self.get(cell)?;
        let (owned, shared, after) = (self.new_block(), self.new_block(), self.new_block());
        self.builder.append_block_param(after, I64);
        let alone = self.cell_is_owned(cell);
        self.builder.ins().brif(alone, owned, &[], shared, &[]);
        self.enter(owned);
        let now = self.cell_field(cell);
        self.retain_value(now, local)?;
        self.builder.ins().jump(after, &[now.into()]);
        self.builder.set_cold_block(shared);
        self.enter(shared);
        let fallback = self.runtime(RuntimeFunction::CellRead, &[cell])?;
        self.builder.ins().jump(after, &[fallback.into()]);
        self.enter(after);
        self.result_of(after)
    }

    /// Puts a value into a cell and gives back the value that was there.
    fn swap_cell(&mut self, cell: LocalId, value: LocalId) -> Made<Value> {
        let cell = self.get(cell)?;
        let new = self.get(value)?;
        let (owned, shared, after) = (self.new_block(), self.new_block(), self.new_block());
        self.builder.append_block_param(after, I64);
        let alone = self.cell_is_owned(cell);
        self.builder.ins().brif(alone, owned, &[], shared, &[]);
        self.enter(owned);
        self.retain_value(new, value)?;
        let before = self.cell_field(cell);
        self.builder
            .ins()
            .store(function::trusted(), new, cell, FIELDS);
        self.builder.ins().jump(after, &[before.into()]);
        self.builder.set_cold_block(shared);
        self.enter(shared);
        let fallback = self.runtime(RuntimeFunction::CellSwap, &[cell, new])?;
        self.builder.ins().jump(after, &[fallback.into()]);
        self.enter(after);
        self.result_of(after)
    }

    /// Puts `after` into the cell if `before` is still there, and lets go of `before` if it did.
    fn replace_cell(&mut self, cell: LocalId, before: LocalId, after: LocalId) -> Made<Value> {
        let cell = self.get(cell)?;
        let old = self.get(before)?;
        let new = self.get(after)?;
        let (owned, shared, done) = (self.new_block(), self.new_block(), self.new_block());
        self.builder.append_block_param(done, I64);
        let alone = self.cell_is_owned(cell);
        self.builder.ins().brif(alone, owned, &[], shared, &[]);
        self.enter(owned);
        let now = self.cell_field(cell);
        let matches = self.builder.ins().icmp(IntCC::Equal, now, old);
        let (same, other) = (self.new_block(), self.new_block());
        self.builder.ins().brif(matches, same, &[], other, &[]);
        self.enter(other);
        let no = self.builder.ins().iconst(I64, 0);
        self.builder.ins().jump(done, &[no.into()]);
        self.enter(same);
        let unchanged = self.builder.ins().icmp(IntCC::Equal, old, new);
        let yes = self.builder.ins().iconst(I64, 1);
        let (keep, change) = (self.new_block(), self.new_block());
        self.builder.ins().brif(unchanged, keep, &[], change, &[]);
        self.enter(keep);
        self.builder.ins().jump(done, &[yes.into()]);
        self.enter(change);
        self.retain_value(new, after)?;
        self.builder
            .ins()
            .store(function::trusted(), new, cell, FIELDS);
        self.drop_value(now, before)?;
        self.builder.ins().jump(done, &[yes.into()]);
        self.builder.set_cold_block(shared);
        self.enter(shared);
        let fallback = self.runtime(RuntimeFunction::CellReplace, &[cell, old, new])?;
        self.builder.ins().jump(done, &[fallback.into()]);
        self.enter(done);
        self.result_of(done)
    }

    /// The one value that the blocks before `after` give it.
    fn result_of(&mut self, after: Block) -> Made<Value> {
        self.builder
            .block_params(after)
            .first()
            .copied()
            .ok_or(Problem::Broken("a cell operation without a result"))
    }
}
