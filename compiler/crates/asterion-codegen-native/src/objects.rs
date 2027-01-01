//! New objects: records, variants, tuples, closures, and arrays.

use asterion_abi::{
    COUNT, ELEMENTS, Kind, LENGTH, MASKED, OWN_ELEMENTS, RuntimeFunction, SHAPE, Shape, WORD,
};
use asterion_mir::{Class, FunctionId, LocalId};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{InstBuilder, SourceLoc, Value};

use crate::function::{self, Translator};
use crate::image::locations;
use crate::problem::{Made, Problem};
use crate::values;

impl Translator<'_, '_> {
    /// The class of a local: whether it holds objects.
    pub(crate) fn class(&self, LocalId(local): LocalId) -> Made<Class> {
        let position = usize::try_from(local).map_err(|_| Problem::TooLarge)?;
        let found = self.function.locals.get(position).map(|local| local.class);
        found.ok_or(Problem::Broken("a local that does not exist"))
    }

    /// Where the code that computes a local is, for the table of the lines. Without a place of its
    /// own, it is after the code before it.
    pub(crate) fn location(&self, LocalId(local): LocalId) -> SourceLoc {
        let position = usize::try_from(local).ok();
        let local = position.and_then(|position| self.function.locals.get(position));
        let site = local.and_then(|local| local.site);
        site.map_or_else(|| self.location, locations::of_value)
    }

    /// 1 if the value of a local is an object, otherwise 0.
    pub(crate) fn is_object(&mut self, local: LocalId) -> Made<Value> {
        let class = self.class(local)?;
        self.is_object_of(class)
    }

    /// 1 if values of the class are objects, else 0.
    pub(crate) fn is_object_of(&mut self, class: Class) -> Made<Value> {
        Ok(match class {
            Class::Number => self.builder.ins().iconst(I64, 0),
            Class::Object => self.builder.ins().iconst(I64, 1),
            Class::Unknown { types, bit } => {
                let types = self.get(types)?;
                let shifted = self.builder.ins().ushr_imm(types, i64::from(bit));
                self.builder.ins().band_imm(shifted, 1)
            }
        })
    }

    /// A new object with fields, of a variant at position `tag`.
    pub(crate) fn new_object(&mut self, tag: u16, fields: &[LocalId]) -> Made<Value> {
        let values = self.all_stored(fields)?;
        self.fill(Kind::Fields, tag, values, fields)
    }

    /// A new closure of a function, with the values that it captures.
    pub(crate) fn new_closure(
        &mut self,
        function: FunctionId,
        captured: &[LocalId],
    ) -> Made<Value> {
        let callee = self.callee(function)?;
        let mut values = vec![self.builder.ins().func_addr(I64, callee)];
        values.extend(self.all_stored(captured)?);
        self.fill(Kind::Closure, 0, values, captured)
    }

    /// The masks of an object, and where each of them is. Its fields are `first` numbers, and then
    /// the values of `counted`, whose classes say which are objects.
    fn masks_of(&mut self, first: usize, counted: &[LocalId]) -> Made<Vec<(Value, i32)>> {
        let fields = u32::try_from(first + counted.len()).map_err(|_| Problem::TooLarge)?;
        let mut masks = Vec::new();
        let mut next = u32::try_from(first).map_err(|_| Problem::TooLarge)?;
        let mut counted = counted.iter();
        for group in 0..fields.div_ceil(MASKED).max(1) {
            let mut mask = self.builder.ins().iconst(I64, 0);
            let end = (group + 1) * MASKED;
            while next < end
                && let Some(local) = counted.next()
            {
                let bit = self.is_object(*local)?;
                let bit = self.builder.ins().ishl_imm(bit, i64::from(next % MASKED));
                mask = self.builder.ins().bor(mask, bit);
                next += 1;
            }
            let offset = asterion_abi::mask_offset(fields, group * MASKED);
            masks.push((mask, offset.ok_or(Problem::TooLarge)?));
        }
        Ok(masks)
    }

    /// An object of a kind with these fields. The last of them are the values of `counted`, whose
    /// classes say which are objects.
    fn fill(
        &mut self,
        kind: Kind,
        tag: u16,
        values: Vec<Value>,
        counted: &[LocalId],
    ) -> Made<Value> {
        let count = u32::try_from(values.len()).map_err(|_| Problem::TooLarge)?;
        let bytes = i64::from(values::field_offset(asterion_abi::words_of(count))?);
        let bytes = self.builder.ins().iconst(I64, bytes);
        let object = self.runtime(RuntimeFunction::Alloc, &[bytes])?;
        let one = self.builder.ins().iconst(I64, 1);
        self.builder
            .ins()
            .store(function::trusted(), one, object, COUNT);
        let shape = Shape {
            kind,
            tag,
            fields: count,
        };
        let shape = self.builder.ins().iconst(I64, shape.word().cast_signed());
        self.builder
            .ins()
            .store(function::trusted(), shape, object, SHAPE);
        for (mask, offset) in self.masks_of(values.len() - counted.len(), counted)? {
            self.builder
                .ins()
                .store(function::trusted(), mask, object, offset);
        }
        for (position, value) in values.into_iter().enumerate() {
            let offset =
                values::field_offset(u32::try_from(position).map_err(|_| Problem::TooLarge)?)?;
            self.builder
                .ins()
                .store(function::trusted(), value, object, offset);
        }
        Ok(object)
    }

    /// A new array whose elements are two words each, with their words one after the other.
    pub(crate) fn new_array_wide(
        &mut self,
        _array: LocalId,
        words: u8,
        elements: &[LocalId],
    ) -> Made<Value> {
        if words != 2 || !elements.len().is_multiple_of(usize::from(words)) {
            return Err(Problem::Broken("a wide array with another shape"));
        }
        let length =
            i64::try_from(elements.len() / usize::from(words)).map_err(|_| Problem::TooLarge)?;
        let length = self.builder.ins().iconst(I64, length);
        let array = self.runtime(RuntimeFunction::ArrayNewWide, &[length])?;
        for (position, element) in elements.iter().enumerate() {
            let value = self.get_stored(*element)?;
            let position = i32::try_from(position).map_err(|_| Problem::TooLarge)?;
            let offset = position.checked_mul(WORD).ok_or(Problem::TooLarge)?;
            let offset = offset.checked_add(OWN_ELEMENTS).ok_or(Problem::TooLarge)?;
            self.builder
                .ins()
                .store(function::trusted(), value, array, offset);
        }
        Ok(array)
    }

    /// A new array with these elements.
    pub(crate) fn new_array(&mut self, _array: LocalId, elements: &[LocalId]) -> Made<Value> {
        let length = i64::try_from(elements.len()).map_err(|_| Problem::TooLarge)?;
        let objects = match elements.first() {
            Some(first) => self.is_object(*first)?,
            None => self.builder.ins().iconst(I64, 0),
        };
        // The array, and the words of its elements, which follow its header (`OWN_ELEMENTS`).
        let bytes = length
            .checked_add(5)
            .ok_or(Problem::TooLarge)?
            .checked_mul(8);
        let bytes = bytes.ok_or(Problem::TooLarge)?;
        let bytes = self.builder.ins().iconst(I64, bytes);
        let array = self.runtime(RuntimeFunction::Alloc, &[bytes])?;
        let one = self.builder.ins().iconst(I64, 1);
        self.builder
            .ins()
            .store(function::trusted(), one, array, COUNT);
        // The kind of an array whose elements are numbers is 4, and one more if they are objects.
        let base =
            Kind::Numbers.code().cast_signed() | length.checked_shl(32).ok_or(Problem::TooLarge)?;
        let shape = self.builder.ins().bor_imm(objects, base);
        self.builder
            .ins()
            .store(function::trusted(), shape, array, SHAPE);
        let length_word = self.builder.ins().iconst(I64, length);
        self.builder
            .ins()
            .store(function::trusted(), length_word, array, LENGTH);
        let start = self.builder.ins().iadd_imm(array, i64::from(OWN_ELEMENTS));
        self.builder
            .ins()
            .store(function::trusted(), start, array, ELEMENTS);
        for (position, element) in elements.iter().enumerate() {
            let value = self.get_stored(*element)?;
            let position = i32::try_from(position).map_err(|_| Problem::TooLarge)?;
            let offset = position.checked_mul(WORD).ok_or(Problem::TooLarge)?;
            let offset = offset.checked_add(OWN_ELEMENTS).ok_or(Problem::TooLarge)?;
            self.builder
                .ins()
                .store(function::trusted(), value, array, offset);
        }
        Ok(array)
    }
}
