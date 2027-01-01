//! Translates the values that `Let` gives locals.

use asterion_abi::{
    CLOSES, ELEMENTS, FIELDS, HEADER, LENGTH, PANICKED, Returns, RuntimeFunction, TAG_SHIFT,
    TEXT_BYTES, TOKEN_MARK,
};
use asterion_mir::{Class, Compared, Comparison, LocalId, Statement, TypeBit, Value as MirValue};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::immediates::{Ieee32, Ieee64};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{Inst, InstBuilder, StackSlotData, StackSlotKind, Value};

use crate::facts::Truth;
use crate::function::{self, AfterPanic, Given, Kind, LastCall, RESULTS, Translator, signature};
use crate::numbers::Operands;
use crate::problem::{Made, Problem};
use crate::symbols::Symbol;

/// The two bits of the first type in a word about types.
const BOTH_BITS: i64 = 1 | 1 << CLOSES;

impl Translator<'_, '_> {
    /// The value for a `Let` of `local`.
    pub(crate) fn value(&mut self, local: LocalId, value: &MirValue) -> Made<Value> {
        match value {
            MirValue::Copy(from) => self.held(*from),
            MirValue::Number(bits) => Ok(self.number(local, *bits)),
            MirValue::Absent => Ok(self.number(local, 0)),
            MirValue::Static(id) => Ok(self.address(Symbol::Static(*id))),
            MirValue::Global(global) => self.global(local, global.0),
            MirValue::Arithmetic {
                operator,
                number,
                left,
                right,
                unfit,
            } => self.arithmetic(*operator, *number, Operands::of(*left, *right), *unfit),
            MirValue::Negate {
                number,
                operand,
                unfit,
            } => self.negate(*number, *operand, *unfit),
            MirValue::Compare {
                operator,
                compared,
                left,
                right,
            } => self.compare_value(*operator, *compared, *left, *right),
            MirValue::Not(operand) => self.not_value(*operand),
            MirValue::Convert { .. }
            | MirValue::Wrapping { .. }
            | MirValue::Bits { .. }
            | MirValue::Float { .. }
            | MirValue::Count { .. } => self.number_value(value),
            MirValue::Call(function, arguments, _) => self.call(local, *function, arguments),
            MirValue::CallClosure(closure, arguments) => {
                self.call_closure(local, *closure, arguments)
            }
            MirValue::Runtime(function, arguments) => {
                self.runtime_value(local, *function, arguments)
            }
            MirValue::New { tag, fields } => self.new_object(*tag, fields),
            MirValue::Closure(function, captured) => self.new_closure(*function, captured),
            MirValue::Array(elements) => self.new_array(local, elements),
            MirValue::ArrayWide { words, elements } => self.new_array_wide(local, *words, elements),
            MirValue::Further(call, position) => self.further_word(*call, *position),
            MirValue::Field(object, field) => self.field(local, *object, *field),
            MirValue::Tag(object) => self.tag(*object),
            MirValue::Length(object) => self.load(*object, LENGTH),
            MirValue::Element(array, position) => self.element(local, *array, *position),
            MirValue::ElementWide {
                array,
                position,
                words: 2,
                word,
            } => self.element_wide(local, *array, *position, *word),
            MirValue::ElementWide { .. } => {
                Err(Problem::Broken("a wide array with another number of words"))
            }
            MirValue::Types(bits) => self.types(bits),
            MirValue::Token(class) => self.token(*class),
        }
    }

    /// The logical not of a word.
    fn not_value(&mut self, operand: LocalId) -> Made<Value> {
        let operand = self.get(operand)?;
        Ok(self.builder.ins().bxor_imm(operand, 1))
    }

    /// The tag of an object.
    fn tag(&mut self, object: LocalId) -> Made<Value> {
        let header = self.load(object, HEADER)?;
        let tag = self.builder.ins().ushr_imm(header, i64::from(TAG_SHIFT));
        Ok(self.builder.ins().band_imm(tag, 0xffff))
    }

    /// A number that the code says, by its bits, in the form of the local that gets it.
    fn number(&mut self, local: LocalId, bits: u64) -> Value {
        match self.kind(local) {
            Kind::Word => self.builder.ins().iconst(I64, bits.cast_signed()),
            Kind::F32 => {
                let bits = u32::try_from(bits & u64::from(u32::MAX)).unwrap_or_default();
                self.builder.ins().f32const(Ieee32::with_bits(bits))
            }
            Kind::F64 => self.builder.ins().f64const(Ieee64::with_bits(bits)),
        }
    }

    /// A comparison, or its constant value when local facts prove it.
    fn compare_value(
        &mut self,
        operator: Comparison,
        compared: Compared,
        left: LocalId,
        right: LocalId,
    ) -> Made<Value> {
        if let Some(truth) = self.current_safety().known() {
            let word = match truth {
                Truth::Holds => 1,
                Truth::Fails => 0,
            };
            return Ok(self.builder.ins().iconst(I64, word));
        }
        self.compare(operator, compared, left, right)
    }

    /// A new token: the address of a place on the stack, which holds its mark and whether the
    /// value of a stop with it is an object.
    fn token(&mut self, class: Class) -> Made<Value> {
        let place = StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3);
        let slot = self.builder.create_sized_stack_slot(place);
        let objects = self.is_object_of(class)?;
        let mark = TOKEN_MARK.cast_signed();
        let word = self.builder.ins().bor_imm(objects, mark);
        self.builder.ins().stack_store(word, slot, 0);
        Ok(self.builder.ins().stack_addr(I64, slot, 0))
    }

    /// A call of a function of the runtime library. One that panics leaves the function with the
    /// message, and the code after it never runs.
    fn runtime_value(
        &mut self,
        local: LocalId,
        function: RuntimeFunction,
        arguments: &[LocalId],
    ) -> Made<Value> {
        if let Some(value) = self.cell_value(local, function, arguments)? {
            return Ok(value);
        }
        let arguments = self.all(arguments)?;
        if let (RuntimeFunction::TextUnit, [text, position]) = (function, arguments.as_slice()) {
            return Ok(self.text_unit(*text, *position));
        }
        if let (RuntimeFunction::MapHold, [map]) = (function, arguments.as_slice()) {
            return Ok(*map);
        }
        if let (RuntimeFunction::TurnTake | RuntimeFunction::TurnGive, [turn]) =
            (function, arguments.as_slice())
        {
            return self.turn(function, *turn);
        }
        if let (RuntimeFunction::Rested, [value, signal]) = (function, arguments.as_slice()) {
            let (value, signal) = (*value, *signal);
            self.last_call = Some(LastCall {
                local,
                given: Given::Pair { value, signal },
            });
            return Ok(value);
        }
        match function.returns() {
            Returns::Pair => self.runtime_pair(local, function, &arguments),
            Returns::Panic => {
                let message = self.runtime(function, &arguments)?;
                if self.after_panic == AfterPanic::LetsGo {
                    let signal = self.builder.ins().iconst(I64, PANICKED.cast_signed());
                    let value = message;
                    self.last_call = Some(LastCall {
                        local,
                        given: Given::Pair { value, signal },
                    });
                    return Ok(self.builder.ins().iconst(I64, 0));
                }
                self.panicked(message);
                let unreached = self.builder.create_block();
                self.enter(unreached);
                Ok(self.builder.ins().iconst(I64, 0))
            }
            Returns::Nothing | Returns::Word | Returns::Lent => self.runtime(function, &arguments),
        }
    }

    /// The byte of a text at a position, or the largest `u32` from its end on, as `ast_text_unit` of
    /// the runtime library gives it. The readers of all formats ask for it at every step (PRG-140), so
    /// it is written here without a call and without a jump. From the end on, the first byte of the
    /// object is read and left out, because what is behind the text can belong to nobody.
    fn text_unit(&mut self, text: Value, position: Value) -> Value {
        let length = self
            .builder
            .ins()
            .load(I64, function::trusted(), text, LENGTH);
        let less = IntCC::UnsignedLessThan;
        let is_inside = self.builder.ins().icmp(less, position, length);
        let place = self.builder.ins().iadd(text, position);
        let place = self.builder.ins().iadd_imm(place, i64::from(TEXT_BYTES));
        let place = self.builder.ins().select(is_inside, place, text);
        let byte = self
            .builder
            .ins()
            .uload8(I64, function::trusted(), place, 0);
        let end = self.builder.ins().iconst(I64, i64::from(u32::MAX));
        self.builder.ins().select(is_inside, byte, end)
    }

    /// The word at `offset` in the object in a local.
    fn load(&mut self, object: LocalId, offset: i32) -> Made<Value> {
        let object = self.get(object)?;
        Ok(self
            .builder
            .ins()
            .load(I64, function::trusted(), object, offset))
    }

    /// The value at a place in memory, in the form that the local has which gets it. An `f32` is in the lower half of its
    /// word.
    fn load_for(&mut self, local: LocalId, place: Value, offset: i32) -> Value {
        let ty = function::type_of(self.kind(local));
        let flags = function::trusted();
        self.builder.ins().load(ty, flags, place, offset)
    }

    fn field(&mut self, local: LocalId, object: LocalId, field: u32) -> Made<Value> {
        let offset = field_offset(field)?;
        let object = self.get(object)?;
        Ok(self.load_for(local, object, offset))
    }

    fn element(&mut self, local: LocalId, array: LocalId, position: LocalId) -> Made<Value> {
        let array = self.get(array)?;
        let position = self.get(position)?;
        let offset = self.builder.ins().ishl_imm(position, 3);
        // The address never changes while the function has the array, so Cranelift may read it once before a loop.
        let once = function::trusted().with_readonly().with_can_move();
        let first = self.builder.ins().load(I64, once, array, ELEMENTS);
        let place = self.builder.ins().iadd(first, offset);
        Ok(self.load_for(local, place, 0))
    }

    fn element_wide(
        &mut self,
        local: LocalId,
        array: LocalId,
        position: LocalId,
        word: u8,
    ) -> Made<Value> {
        if word >= 2 {
            return Err(Problem::Broken("a wide array with another number of words"));
        }
        let array = self.get(array)?;
        let position = self.get(position)?;
        let offset = self.builder.ins().ishl_imm(position, 4);
        let offset = self.builder.ins().iadd_imm(offset, i64::from(word) * 8);
        let once = function::trusted().with_readonly().with_can_move();
        let first = self.builder.ins().load(I64, once, array, ELEMENTS);
        let place = self.builder.ins().iadd(first, offset);
        Ok(self.load_for(local, place, 0))
    }

    fn global(&mut self, local: LocalId, global: u32) -> Made<Value> {
        let base = self.address(Symbol::Globals);
        let offset = i32::try_from(global).map_err(|_| Problem::TooLarge)?;
        Ok(self.load_for(local, base, offset * 8))
    }

    /// The values of locals.
    pub(crate) fn all(&mut self, locals: &[LocalId]) -> Made<Vec<Value>> {
        locals.iter().map(|local| self.get(*local)).collect()
    }

    /// The values of locals in the form in which they go into memory.
    pub(crate) fn all_stored(&mut self, locals: &[LocalId]) -> Made<Vec<Value>> {
        locals.iter().map(|local| self.get_stored(*local)).collect()
    }

    fn call(
        &mut self,
        local: LocalId,
        function: asterion_mir::FunctionId,
        arguments: &[LocalId],
    ) -> Made<Value> {
        let arguments = self.all(arguments)?;
        let callee = self.callee(function)?;
        let call = self.builder.ins().call(callee, &arguments);
        self.results(local, call)
    }

    /// The value that a call gave back. Its stop signal is kept for a `Stopped` after it.
    fn results(&mut self, local: LocalId, call: Inst) -> Made<Value> {
        let [value, signal, further @ ..] = self.builder.inst_results(call) else {
            return Err(Problem::Broken("a call without a value and a signal"));
        };
        let (value, signal, further) = (*value, *signal, further.to_vec());
        if !further.is_empty() {
            self.further.insert(local, further);
        }
        self.last_call = Some(LastCall {
            local,
            given: Given::Pair { value, signal },
        });
        Ok(value)
    }

    /// A further word that a call gave back.
    fn further_word(&self, call: LocalId, position: u32) -> Made<Value> {
        let position = usize::try_from(position).ok();
        let words = self.further.get(&call);
        let word = words.zip(position).and_then(|(words, at)| words.get(at));
        word.copied()
            .ok_or(Problem::Broken("a further word that no call gave"))
    }

    /// Calls a function of the runtime library that gives back a value and a stop signal.
    fn runtime_pair(
        &mut self,
        local: LocalId,
        function: RuntimeFunction,
        arguments: &[Value],
    ) -> Made<Value> {
        let table = self.address(Symbol::Table);
        let offset = i32::try_from(function.index() * 8).map_err(|_| Problem::TooLarge)?;
        let code = self
            .builder
            .ins()
            .load(I64, function::trusted(), table, offset);
        let signature = self
            .builder
            .import_signature(signature(arguments.len(), RESULTS));
        let call = self.builder.ins().call_indirect(signature, code, arguments);
        self.results(local, call)
    }

    fn call_closure(
        &mut self,
        local: LocalId,
        closure: LocalId,
        arguments: &[LocalId],
    ) -> Made<Value> {
        let closure = self.get(closure)?;
        let mut all = vec![closure];
        all.extend(self.all(arguments)?);
        let code = self
            .builder
            .ins()
            .load(I64, function::trusted(), closure, FIELDS);
        let signature = self.builder.import_signature(signature(all.len(), RESULTS));
        let call = self.builder.ins().call_indirect(signature, code, &all);
        self.results(local, call)
    }

    /// Calls a function of the runtime library through the table. A function that gives back
    /// nothing gives zero, and one that panics gives the message, which comes back only inside
    /// `catch_panic`.
    pub(crate) fn runtime(
        &mut self,
        function: RuntimeFunction,
        arguments: &[Value],
    ) -> Made<Value> {
        let table = self.address(Symbol::Table);
        let offset = i32::try_from(function.index() * 8).map_err(|_| Problem::TooLarge)?;
        let code = self
            .builder
            .ins()
            .load(I64, function::trusted(), table, offset);
        let results = match function.returns() {
            Returns::Nothing => 0,
            Returns::Word | Returns::Lent | Returns::Panic => 1,
            Returns::Pair => 2,
        };
        let signature = self
            .builder
            .import_signature(signature(arguments.len(), results));
        let call = self.builder.ins().call_indirect(signature, code, arguments);
        let first = self.builder.inst_results(call).first().copied();
        match function.returns() {
            Returns::Nothing => Ok(self.builder.ins().iconst(I64, 0)),
            Returns::Word | Returns::Lent | Returns::Pair | Returns::Panic => {
                first.ok_or(Problem::Broken("no result"))
            }
        }
    }

    fn types(&mut self, bits: &[TypeBit]) -> Made<Value> {
        let mut word = self.builder.ins().iconst(I64, 0);
        for (position, bit) in bits.iter().enumerate() {
            let position = i64::try_from(position).map_err(|_| Problem::TooLarge)?;
            let value = match bit {
                TypeBit::Number => continue,
                TypeBit::Object => self.builder.ins().iconst(I64, 1),
                TypeBit::Closing => self.builder.ins().iconst(I64, BOTH_BITS),
                TypeBit::Nullable => self.builder.ins().iconst(I64, 1 << CLOSES),
                TypeBit::From { types, bit } => {
                    let types = self.get(*types)?;
                    let shifted = self.builder.ins().ushr_imm(types, i64::from(*bit));
                    self.builder.ins().band_imm(shifted, BOTH_BITS)
                }
            };
            let value = self.builder.ins().ishl_imm(value, position);
            word = self.builder.ins().bor(word, value);
        }
        Ok(word)
    }

    fn compare(
        &mut self,
        operator: Comparison,
        compared: Compared,
        left: LocalId,
        right: LocalId,
    ) -> Made<Value> {
        match compared {
            Compared::Number(number) => {
                self.compare_numbers(operator, number, Operands::of(left, right))
            }
            Compared::Word => {
                let (left, right) = (self.get(left)?, self.get(right)?);
                Ok(self.compare_words(operator, left, right))
            }
            Compared::Text => {
                let (left, right) = (self.get(left)?, self.get(right)?);
                self.compare_text(operator, left, right)
            }
        }
    }
}

/// Where field `field` of an object is.
pub(crate) fn field_offset(field: u32) -> Made<i32> {
    let field = i32::try_from(field).map_err(|_| Problem::TooLarge)?;
    field
        .checked_mul(8)
        .and_then(|offset| offset.checked_add(FIELDS))
        .ok_or(Problem::TooLarge)
}

/// Where the code goes after the statement at `position`, if that only panics.
pub(crate) fn after_panic(statements: &[Statement], position: usize) -> AfterPanic {
    let mut left = statements.iter().skip(position);
    let Some(Statement::Let(_, MirValue::Runtime(function, _))) = left.next() else {
        return AfterPanic::Leaves;
    };
    let is_count =
        |statement: &&Statement| matches!(statement, Statement::Dup(_) | Statement::Drop(_));
    let counts = left.clone().take_while(is_count).count();
    let is_checked = matches!(left.nth(counts), Some(Statement::Stopped { .. }));
    if function.returns() == Returns::Panic && counts > 0 && is_checked {
        AfterPanic::LetsGo
    } else {
        AfterPanic::Leaves
    }
}

/// Where the rarely run code of a block starts: if a block ends in a panic or leaves the function,
/// its statements after the last one with blocks inside, which may be run often.
pub(crate) fn rare_from(statements: &[Statement]) -> Option<usize> {
    if !matches!(
        statements.last(),
        Some(Statement::Panic(..) | Statement::Unwind { .. })
    ) {
        return None;
    }
    let inside = statements.iter().rposition(|statement| {
        matches!(
            statement,
            Statement::If { .. }
                | Statement::Switch { .. }
                | Statement::Loop(..)
                | Statement::Labeled(..)
                | Statement::Stopped { .. }
        )
    });
    Some(inside.map_or(0, |position| position + 1))
}
