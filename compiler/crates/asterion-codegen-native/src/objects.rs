//! New objects: records, variants, tuples, closures, and arrays.

use asterion_abi::{COUNT, Kind, MASK, MAX_FIELDS, RuntimeFunction, SHAPE, Shape};
use asterion_mir::{Class, FunctionId, LocalId};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{InstBuilder, Value};

use crate::function::{self, Translator};
use crate::problem::{Made, Problem};
use crate::values;

impl Translator<'_, '_> {
    /// The class of a local: whether it holds objects.
    pub(crate) fn class(&self, LocalId(local): LocalId) -> Made<Class> {
        let position = usize::try_from(local).map_err(|_| Problem::TooLarge)?;
        let found = self.function.locals.get(position).map(|local| local.class);
        found.ok_or(Problem::Broken("a local that does not exist"))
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

    /// An object of a kind with these fields. The last of them are the values of `counted`, whose
    /// classes say which are objects.
    fn fill(
        &mut self,
        kind: Kind,
        tag: u16,
        values: Vec<Value>,
        counted: &[LocalId],
    ) -> Made<Value> {
        if values.len() > MAX_FIELDS {
            return Err(Problem::TooLarge);
        }
        let count = u32::try_from(values.len()).map_err(|_| Problem::TooLarge)?;
        let bytes = i64::from(values::field_offset(count)?);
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
        let first = values.len() - counted.len();
        let mut mask = self.builder.ins().iconst(I64, 0);
        for (position, local) in counted.iter().enumerate() {
            let bit = self.is_object(*local)?;
            let at = i64::try_from(first + position).map_err(|_| Problem::TooLarge)?;
            let bit = self.builder.ins().ishl_imm(bit, at);
            mask = self.builder.ins().bor(mask, bit);
        }
        self.builder
            .ins()
            .store(function::trusted(), mask, object, MASK);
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
