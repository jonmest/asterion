//! The raw operations that change an array in place when only this function can reach it.

use asterion_abi::{ARRAY_LOCKED, ARRAY_WIDE, COUNT, ELEMENTS, HEADER, Kind, LENGTH, SHAPE};
use asterion_mir::{LocalId, Statement};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::types::{I32, I64};
use cranelift_codegen::ir::{Block, InstBuilder, Value};

use crate::function::{self, Translator};
use crate::problem::{Made, Problem};

impl Translator<'_, '_> {
    /// Tries to put an element into an array at a position, and says whether it did.
    pub(crate) fn try_set(
        &mut self,
        array: Value,
        position: LocalId,
        first: LocalId,
        second: Option<LocalId>,
    ) -> Made<Value> {
        match second {
            Some(second) => self.try_set_wide(array, position, first, second),
            None => self.try_set_narrow(array, position, first),
        }
    }

    /// Tries to add an element at the end of an array, and says whether it did.
    pub(crate) fn try_push(
        &mut self,
        array: Value,
        first: LocalId,
        second: Option<LocalId>,
        objects: Option<LocalId>,
    ) -> Made<Value> {
        match (second, objects) {
            (Some(second), _) => self.try_push_wide(array, first, second),
            (None, Some(objects)) => self.try_push_narrow(array, first, objects),
            (None, None) => Err(Problem::Broken("a narrow push without objects")),
        }
    }

    fn try_set_narrow(&mut self, array_v: Value, position: LocalId, first: LocalId) -> Made<Value> {
        let position_v = self.get(position)?;
        let shape = self.word_at(array_v, SHAPE);
        let count = self.count_word(array_v);
        let length = self.word_at(array_v, LENGTH);
        let at_once = self.equal_one(count);
        let free = self.shape_is(shape, ARRAY_LOCKED | ARRAY_WIDE, 0)?;
        let fits = self.less(position_v, length);
        let ok = self.and(at_once, free);
        let ok = self.and(ok, fits);
        let after = self.branch_for_try(ok);
        let place = self.element_place(array_v, position_v, 3);
        let stored = self.get_stored(first)?;
        let is_objects = self.is_kind(shape, Kind::Objects)?;
        let (objects, numbers) = (self.new_block(), self.new_block());
        self.builder
            .ins()
            .brif(is_objects, objects, &[], numbers, &[]);
        self.enter(numbers);
        self.builder
            .ins()
            .store(function::trusted(), stored, place, 0);
        self.jump_try(after, 1);
        self.enter(objects);
        let old = self.load_word(place, 0);
        self.dup(first)?;
        self.builder
            .ins()
            .store(function::trusted(), stored, place, 0);
        self.drop_object(old)?;
        self.jump_try(after, 1);
        self.after_try(after)
    }

    fn try_set_wide(
        &mut self,
        array_v: Value,
        position: LocalId,
        first: LocalId,
        second: LocalId,
    ) -> Made<Value> {
        let position_v = self.get(position)?;
        let shape = self.word_at(array_v, SHAPE);
        let count = self.count_word(array_v);
        let length = self.word_at(array_v, LENGTH);
        let at_once = self.equal_one(count);
        let free = self.shape_is(shape, ARRAY_LOCKED | ARRAY_WIDE, ARRAY_WIDE)?;
        let numbers = self.is_kind(shape, Kind::Numbers)?;
        let fits = self.less(position_v, length);
        let ok = self.and(at_once, free);
        let ok = self.and(ok, numbers);
        let ok = self.and(ok, fits);
        let after = self.branch_for_try(ok);
        let place = self.element_place(array_v, position_v, 4);
        self.store_words(place, first, second)?;
        self.jump_try(after, 1);
        self.after_try(after)
    }

    fn try_push_narrow(&mut self, array_v: Value, first: LocalId, objects: LocalId) -> Made<Value> {
        let objects_v = self.get(objects)?;
        let shape = self.word_at(array_v, SHAPE);
        let count = self.count_word(array_v);
        let length = self.word_at(array_v, LENGTH);
        let room = self.builder.ins().ushr_imm(shape, 32);
        let at_once = self.equal_one(count);
        let free = self.shape_is(shape, ARRAY_LOCKED | ARRAY_WIDE, 0)?;
        let fits = self.less(length, room);
        let ok = self.and(at_once, free);
        let ok = self.and(ok, fits);
        let after = self.branch_for_try(ok);
        let place = self.element_place(array_v, length, 3);
        let is_zero = self.builder.ins().icmp_imm(IntCC::Equal, objects_v, 0);
        let numbers = self.is_kind(shape, Kind::Numbers)?;
        let is_numbers = self.builder.ins().band(numbers, is_zero);
        let (numbers, objects) = (self.new_block(), self.new_block());
        self.builder
            .ins()
            .brif(is_numbers, numbers, &[], objects, &[]);
        self.enter(numbers);
        let stored = self.get_stored(first)?;
        self.builder
            .ins()
            .store(function::trusted(), stored, place, 0);
        self.lengthen(array_v, length);
        self.jump_try(after, 1);
        self.enter(objects);
        let shape = self.with_kind(shape, Kind::Objects)?;
        self.builder
            .ins()
            .store(function::trusted(), shape, array_v, SHAPE);
        let header = self.load_word(array_v, HEADER);
        let cleared = self.builder.ins().band_imm(header, !0xff_i64);
        let code = i64::try_from(Kind::Objects.code()).map_err(|_| Problem::TooLarge)?;
        let header = self.builder.ins().bor_imm(cleared, code);
        self.builder
            .ins()
            .store(function::trusted(), header, array_v, HEADER);
        self.dup(first)?;
        let stored = self.get_stored(first)?;
        self.builder
            .ins()
            .store(function::trusted(), stored, place, 0);
        self.lengthen(array_v, length);
        self.jump_try(after, 1);
        self.after_try(after)
    }

    fn try_push_wide(&mut self, array_v: Value, first: LocalId, second: LocalId) -> Made<Value> {
        let shape = self.word_at(array_v, SHAPE);
        let count = self.count_word(array_v);
        let length = self.word_at(array_v, LENGTH);
        let room = self.builder.ins().ushr_imm(shape, 32);
        let at_once = self.equal_one(count);
        let free = self.shape_is(shape, ARRAY_LOCKED | ARRAY_WIDE, ARRAY_WIDE)?;
        let numbers = self.is_kind(shape, Kind::Numbers)?;
        let fits = self.less(length, room);
        let ok = self.and(at_once, free);
        let ok = self.and(ok, numbers);
        let ok = self.and(ok, fits);
        let after = self.branch_for_try(ok);
        let place = self.element_place(array_v, length, 4);
        self.store_words(place, first, second)?;
        self.lengthen(array_v, length);
        self.jump_try(after, 1);
        self.after_try(after)
    }

    /// A branch between the code that changes the array and the code that says it did not.
    fn branch_for_try(&mut self, ok: Value) -> Block {
        let (fast, slow, after) = (self.new_block(), self.new_block(), self.new_block());
        self.builder.append_block_param(after, I64);
        self.builder.ins().brif(ok, fast, &[], slow, &[]);
        self.builder.set_cold_block(slow);
        self.enter(slow);
        self.jump_try(after, 0);
        self.enter(fast);
        after
    }

    fn jump_try(&mut self, after: Block, status: i64) {
        let status = self.builder.ins().iconst(I64, status);
        self.builder.ins().jump(after, &[status.into()]);
    }

    fn after_try(&mut self, after: Block) -> Made<Value> {
        self.enter(after);
        let params = self.builder.block_params(after);
        params
            .first()
            .copied()
            .ok_or(Problem::Broken("a try without a result"))
    }

    fn word_at(&mut self, object: Value, offset: i32) -> Value {
        self.load_word(object, offset)
    }

    fn count_word(&mut self, array: Value) -> Value {
        self.builder
            .ins()
            .load(I32, function::trusted(), array, COUNT)
    }

    fn load_word(&mut self, place: Value, offset: i32) -> Value {
        self.builder
            .ins()
            .load(I64, function::trusted(), place, offset)
    }

    fn element_place(&mut self, array: Value, position: Value, shift: i64) -> Value {
        let once = function::trusted().with_readonly().with_can_move();
        let elements = self.builder.ins().load(I64, once, array, ELEMENTS);
        let offset = self.builder.ins().ishl_imm(position, shift);
        self.builder.ins().iadd(elements, offset)
    }

    fn store_words(&mut self, place: Value, first: LocalId, second: LocalId) -> Made<()> {
        let first = self.get_stored(first)?;
        let second = self.get_stored(second)?;
        let offsets = [(first, 0), (second, 8)];
        for (value, offset) in offsets {
            self.builder
                .ins()
                .store(function::trusted(), value, place, offset);
        }
        Ok(())
    }

    fn lengthen(&mut self, array: Value, length: Value) {
        let longer = self.builder.ins().iadd_imm(length, 1);
        self.builder
            .ins()
            .store(function::trusted(), longer, array, LENGTH);
    }

    fn equal_one(&mut self, value: Value) -> Value {
        self.builder.ins().icmp_imm(IntCC::Equal, value, 1)
    }

    fn less(&mut self, left: Value, right: Value) -> Value {
        self.builder
            .ins()
            .icmp(IntCC::UnsignedLessThan, left, right)
    }

    fn and(&mut self, one: Value, other: Value) -> Value {
        self.builder.ins().band(one, other)
    }

    fn shape_is(&mut self, shape: Value, bits: u64, wanted: u64) -> Made<Value> {
        let mask = i64::try_from(bits).map_err(|_| Problem::TooLarge)?;
        let wanted = i64::try_from(wanted).map_err(|_| Problem::TooLarge)?;
        let masked = self.builder.ins().band_imm(shape, mask);
        Ok(self.builder.ins().icmp_imm(IntCC::Equal, masked, wanted))
    }

    fn kind_of(&mut self, shape: Value) -> Value {
        self.builder.ins().band_imm(shape, 0xff)
    }

    fn is_kind(&mut self, shape: Value, kind: Kind) -> Made<Value> {
        let kind = i64::try_from(kind.code()).map_err(|_| Problem::TooLarge)?;
        let code = self.kind_of(shape);
        Ok(self.builder.ins().icmp_imm(IntCC::Equal, code, kind))
    }

    fn with_kind(&mut self, shape: Value, kind: Kind) -> Made<Value> {
        let kind = i64::try_from(kind.code()).map_err(|_| Problem::TooLarge)?;
        let cleared = self.builder.ins().band_imm(shape, !0xff_i64);
        Ok(self.builder.ins().bor_imm(cleared, kind))
    }

    /// Translates a `TrySet` or `TryPush` after its branches.
    pub(crate) fn translate_try(&mut self, statement: &Statement) -> Made<()> {
        if let Statement::TrySet {
            changed,
            result,
            array,
            position,
            first,
            second,
        } = statement
        {
            let array = self.get(*array)?;
            let status = self.try_set(array, *position, *first, *second)?;
            self.set(*changed, status)?;
            return self.set(*result, array);
        }
        if let Statement::TryPush {
            changed,
            result,
            array,
            first,
            second,
            objects,
        } = statement
        {
            let array = self.get(*array)?;
            let status = self.try_push(array, *first, *second, *objects)?;
            self.set(*changed, status)?;
            return self.set(*result, array);
        }
        Ok(())
    }
}
