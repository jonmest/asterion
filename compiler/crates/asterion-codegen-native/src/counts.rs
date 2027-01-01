//! Changes of reference counts, inline: plain while one task owns an object (a positive count),
//! nothing for static objects (count zero), and a call of the runtime library for the rest
//! (`0027-the-native-target.md`, the scheme of Lean 4). A value stored into a shared object becomes
//! shared as well.

use asterion_abi::{COUNT, MOST_REFERENCES, RuntimeFunction};
use asterion_mir::{Class, LocalId};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{I32, I64};
use cranelift_codegen::ir::{Block, InstBuilder, Value};

use crate::function::{self, Translator};
use crate::problem::Made;
use crate::values;

impl Translator<'_, '_> {
    /// Adds a reference to the object in a local.
    pub(crate) fn dup(&mut self, local: LocalId) -> Made<()> {
        if self.is_static(local)? {
            return Ok(());
        }
        if self.cold {
            return self.call_counted(local, RuntimeFunction::Retain);
        }
        let object = self.get(local)?;
        self.retain_value(object, local)
    }

    /// Adds a reference to `object`, which is of the class of the local `like`.
    pub(crate) fn retain_value(&mut self, object: Value, like: LocalId) -> Made<()> {
        let Some(after) = self.counted(like, object)? else {
            return Ok(());
        };
        let count = self
            .builder
            .ins()
            .load(I32, function::trusted(), object, COUNT);
        let (plain, other, shared) = (
            self.builder.create_block(),
            self.builder.create_block(),
            self.builder.create_block(),
        );
        let positive = self
            .builder
            .ins()
            .icmp_imm(IntCC::SignedGreaterThan, count, 0);
        self.builder.ins().brif(positive, plain, &[], other, &[]);
        self.enter(plain);
        let more = self.builder.ins().iadd_imm(count, 1);
        let most = i64::from(i32::try_from(MOST_REFERENCES).unwrap_or(i32::MAX));
        let at_most = self
            .builder
            .ins()
            .icmp_imm(IntCC::SignedGreaterThanOrEqual, count, most);
        let word = self.builder.ins().select(at_most, count, more);
        self.builder
            .ins()
            .store(function::trusted(), word, object, COUNT);
        self.builder.ins().jump(after, &[]);
        self.enter(other);
        let negative = self.builder.ins().icmp_imm(IntCC::SignedLessThan, count, 0);
        self.builder.ins().brif(negative, shared, &[], after, &[]);
        self.enter(shared);
        self.runtime(RuntimeFunction::RetainShared, &[object])?;
        self.builder.ins().jump(after, &[]);
        self.enter(after);
        Ok(())
    }

    /// Lets go of the reference to the object in a local. The local always holds an object here:
    /// the counts never let go of a local that has no value yet, which the check of MIR proves.
    pub(crate) fn drop_local(&mut self, local: LocalId) -> Made<()> {
        if self.is_static(local)? {
            return Ok(());
        }
        if self.cold {
            return self.call_counted(local, RuntimeFunction::Drop);
        }
        let object = self.get(local)?;
        self.drop_value(object, local)
    }

    /// Changes a field of an object, and lets go of the value that it held, which is of the same
    /// class as the new one in `value`.
    pub(crate) fn set_field(&mut self, object: LocalId, field: u32, value: LocalId) -> Made<()> {
        let object = self.get(object)?;
        let offset = values::field_offset(field)?;
        let old = self
            .builder
            .ins()
            .load(I64, function::trusted(), object, offset);
        // Share the new value before another task can reach it through the field.
        self.share_into(object, value)?;
        let new = self.get_stored(value)?;
        self.builder
            .ins()
            .store(function::trusted(), new, object, offset);
        self.drop_value(old, value)
    }

    /// Takes or gives back the turn of a handler (EFF-33), if another task can have the handler. Its turn is shared
    /// then: `async.scope` marks the handlers of its tasks when it opens, before anybody can start one, and a clause
    /// runs as part of the code under its `handle`. So a turn that is not shared when a clause begins has no task
    /// that waits for it or could take it, also if the clause itself starts tasks.
    pub(crate) fn turn(&mut self, function: RuntimeFunction, turn: Value) -> Made<Value> {
        let count = self
            .builder
            .ins()
            .load(I32, function::trusted(), turn, COUNT);
        let (shared, after) = (self.builder.create_block(), self.builder.create_block());
        let is_shared = self.builder.ins().icmp_imm(IntCC::SignedLessThan, count, 0);
        self.builder.ins().brif(is_shared, shared, &[], after, &[]);
        self.enter(shared);
        self.runtime(function, &[turn])?;
        self.builder.ins().jump(after, &[]);
        self.enter(after);
        Ok(self.builder.ins().iconst(I64, 0))
    }

    /// Marks the value in a local as shared between tasks when the object that it was stored into
    /// is: other tasks can reach it from there (decision 0027).
    fn share_into(&mut self, object: Value, value: LocalId) -> Made<()> {
        let new = self.get(value)?;
        let Some(after) = self.counted(value, new)? else {
            return Ok(());
        };
        let count = self
            .builder
            .ins()
            .load(I32, function::trusted(), object, COUNT);
        let share = self.builder.create_block();
        let shared = self.builder.ins().icmp_imm(IntCC::SignedLessThan, count, 0);
        self.builder.ins().brif(shared, share, &[], after, &[]);
        self.builder.set_cold_block(share);
        self.enter(share);
        self.runtime(RuntimeFunction::Share, &[new])?;
        self.builder.ins().jump(after, &[]);
        self.enter(after);
        Ok(())
    }

    /// Lets go of a reference to `object`, which is of the class of the local `like`.
    pub(crate) fn drop_value(&mut self, object: Value, like: LocalId) -> Made<()> {
        let Some(after) = self.counted(like, object)? else {
            return Ok(());
        };
        self.drop_words(object, after)
    }

    /// Lets go of a reference to an object in several words of memory that is not in a local.
    pub(crate) fn drop_object(&mut self, object: Value) -> Made<()> {
        let after = self.builder.create_block();
        let work = self.builder.create_block();
        let zero = self.builder.ins().icmp_imm(IntCC::Equal, object, 0);
        self.builder.ins().brif(zero, after, &[], work, &[]);
        self.enter(work);
        self.drop_words(object, after)
    }

    /// Lets go of a reference to an object, and goes on in `after`.
    fn drop_words(&mut self, object: Value, after: Block) -> Made<()> {
        let count = self
            .builder
            .ins()
            .load(I32, function::trusted(), object, COUNT);
        let (plain, other, release) = (
            self.builder.create_block(),
            self.builder.create_block(),
            self.builder.create_block(),
        );
        let many = self
            .builder
            .ins()
            .icmp_imm(IntCC::SignedGreaterThanOrEqual, count, 2);
        self.builder.ins().brif(many, plain, &[], other, &[]);
        self.enter(plain);
        let fewer = self.builder.ins().iadd_imm(count, -1);
        let most = i64::from(i32::try_from(MOST_REFERENCES).unwrap_or(i32::MAX));
        let at_most = self
            .builder
            .ins()
            .icmp_imm(IntCC::SignedGreaterThanOrEqual, count, most);
        let word = self.builder.ins().select(at_most, count, fewer);
        self.builder
            .ins()
            .store(function::trusted(), word, object, COUNT);
        self.builder.ins().jump(after, &[]);
        self.enter(other);
        let not_static = self.builder.ins().icmp_imm(IntCC::NotEqual, count, 0);
        self.builder
            .ins()
            .brif(not_static, release, &[], after, &[]);
        self.builder.set_cold_block(release);
        self.enter(release);
        self.runtime(RuntimeFunction::Release, &[object])?;
        self.builder.ins().jump(after, &[]);
        self.enter(after);
        Ok(())
    }

    /// Changes the count of the value in a local with one call of the runtime library, which does
    /// all that the inline code does: where the code is rarely run, one call is shorter than the
    /// branches, and a program with many such places compiles faster. For a local whose class
    /// depends on a type parameter, the call is made only if the value is an object.
    fn call_counted(&mut self, local: LocalId, function: RuntimeFunction) -> Made<()> {
        let class = self.class(local)?;
        let object = self.get(local)?;
        match class {
            Class::Number => {}
            Class::Object => {
                self.runtime(function, &[object])?;
            }
            Class::Unknown { .. } => {
                let is_object = self.is_object(local)?;
                let (call, after) = (self.builder.create_block(), self.builder.create_block());
                self.builder.ins().brif(is_object, call, &[], after, &[]);
                self.enter(call);
                self.runtime(function, &[object])?;
                self.builder.ins().jump(after, &[]);
                self.enter(after);
            }
        }
        Ok(())
    }

    /// The block after the change of the count of a value of the class of a local, or `None` if
    /// the local never holds objects. For a local whose class depends on a type parameter, the
    /// code jumps to that block already when it holds a number. A zero is no object, such as an
    /// absent optional value, and goes to that block too.
    fn counted(&mut self, local: LocalId, object: Value) -> Made<Option<Block>> {
        let class = self.class(local)?;
        match class {
            Class::Number => Ok(None),
            Class::Object => {
                let after = self.builder.create_block();
                let work = self.builder.create_block();
                let zero = self.builder.ins().icmp_imm(IntCC::Equal, object, 0);
                self.builder.ins().brif(zero, after, &[], work, &[]);
                self.enter(work);
                Ok(Some(after))
            }
            Class::Unknown { .. } => {
                let is_object = self.is_object(local)?;
                let (change, after) = (self.builder.create_block(), self.builder.create_block());
                self.builder.ins().brif(is_object, change, &[], after, &[]);
                self.enter(change);
                let work = self.builder.create_block();
                let zero = self.builder.ins().icmp_imm(IntCC::Equal, object, 0);
                self.builder.ins().brif(zero, after, &[], work, &[]);
                self.enter(work);
                Ok(Some(after))
            }
        }
    }
}
