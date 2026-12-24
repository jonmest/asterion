//! New objects: records, variants, tuples, closures, and arrays.

use asterion_abi::{COUNT, Kind, MASK, MASKED, RuntimeFunction, SHAPE, Shape};
use asterion_mir::{Class, FunctionId, LocalId};
use cranelift_codegen::ir::condcodes::IntCC;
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
        let values = self.all(fields)?;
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
        values.extend(self.all(captured)?);
        self.fill(Kind::Closure, 0, values, captured)
    }

    /// 1 if `object` has one reference and the shape and mask of a new object with this tag and
    /// fields, otherwise 0.
    pub(crate) fn reusable(
        &mut self,
        object: LocalId,
        tag: u16,
        fields: &[LocalId],
    ) -> Made<Value> {
        let count = u32::try_from(fields.len()).map_err(|_| Problem::TooLarge)?;
        let shape = Shape {
            kind: Kind::Fields,
            tag,
            fields: count,
        };
        let shape = self.builder.ins().iconst(I64, shape.word().cast_signed());
        let base = self.get(object)?;
        let references = self
            .builder
            .ins()
            .load(I64, function::trusted(), base, COUNT);
        let actual_shape = self
            .builder
            .ins()
            .load(I64, function::trusted(), base, SHAPE);
        let any = self.builder.ins().icmp_imm(IntCC::Equal, references, 1);
        let same_shape = self.builder.ins().icmp(IntCC::Equal, actual_shape, shape);
        let mut all = self.builder.ins().band(any, same_shape);
        for (mask, offset) in self.masks_of(0, fields)? {
            // An object of another shape can end before the masks after the fields of this one.
            let place = if offset == MASK {
                base
            } else {
                let there = self.builder.ins().iadd_imm(base, i64::from(offset - MASK));
                self.builder.ins().select(same_shape, there, base)
            };
            let actual = self
                .builder
                .ins()
                .load(I64, function::trusted(), place, MASK);
            let same_mask = self.builder.ins().icmp(IntCC::Equal, actual, mask);
            all = self.builder.ins().band(all, same_mask);
        }
        Ok(self.builder.ins().uextend(I64, all))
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

    /// A new array with these elements.
    pub(crate) fn new_array(&mut self, _array: LocalId, elements: &[LocalId]) -> Made<Value> {
        let length = i64::try_from(elements.len()).map_err(|_| Problem::TooLarge)?;
        let length = self.builder.ins().iconst(I64, length);
        let objects = match elements.first() {
            Some(first) => self.is_object(*first)?,
            None => self.builder.ins().iconst(I64, 0),
        };
        let array = self.runtime(RuntimeFunction::ArrayNew, &[length, objects])?;
        for (position, element) in elements.iter().enumerate() {
            let value = self.get(*element)?;
            let offset =
                values::field_offset(u32::try_from(position).map_err(|_| Problem::TooLarge)?)?;
            self.builder
                .ins()
                .store(function::trusted(), value, array, offset);
        }
        Ok(array)
    }
}
