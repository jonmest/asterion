//! New objects: records, variants, tuples, closures, and arrays.

use asterion_abi::{
    CLOSES, ELEMENTS, HEADER, HEADER_MASKED, Kind, LENGTH, MASKED, MAX_FIELDS, OWN_ELEMENTS,
    RuntimeFunction, SHAPE, Shape, WIDE_ALLOC, WORD,
};
use asterion_mir::{Class, FunctionId, LocalId};
use cranelift_codegen::ir::types::I64;
use cranelift_codegen::ir::{InstBuilder, SourceLoc, Value};

use crate::function::{self, Translator};
use crate::image::locations;
use crate::problem::{Made, Problem};
use crate::values;

/// A mask word with where it is.
struct Mask {
    /// The word with the bits of its fields.
    value: Value,
    /// Where it is in the object.
    offset: i32,
}

/// The first mask bits of a header and the masks after the fields, with where each is.
struct Masks {
    /// The mask bits in the header.
    head: Value,
    /// The mask words after the fields.
    extras: Vec<Mask>,
}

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
                let objects = self.builder.ins().ushr_imm(types, i64::from(bit));
                let closing = self
                    .builder
                    .ins()
                    .ushr_imm(types, i64::from(bit.saturating_add(CLOSES)));
                let either = self.builder.ins().bor(objects, closing);
                self.builder.ins().band_imm(either, 1)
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

    /// The mask bits of a field that is known to hold an object, or not.
    fn mark_known(field: u32, head: &mut u64, extras: &mut [u64]) -> Made<()> {
        if field < HEADER_MASKED {
            *head |= 1_u64 << (28 + field);
            return Ok(());
        }
        let rest = field - HEADER_MASKED;
        let group = usize::try_from(rest / MASKED).map_err(|_| Problem::TooLarge)?;
        let bits = extras.get_mut(group).ok_or(Problem::TooLarge)?;
        *bits |= 1_u64 << (rest % MASKED);
        Ok(())
    }

    /// A mask word with the bits `bits` and the runtime bits of `runtime`, if any.
    fn mask_value(&mut self, runtime: Option<Value>, bits: u64) -> Value {
        match runtime {
            Some(value) if bits == 0 => value,
            Some(value) => {
                let constant = self.builder.ins().iconst(I64, bits.cast_signed());
                self.builder.ins().bor(constant, value)
            }
            None => self.builder.ins().iconst(I64, bits.cast_signed()),
        }
    }

    /// The mask of the first fields and the further mask words of an object. Its fields are
    /// `first` numbers, and then the values of `counted`, whose classes say which are objects.
    fn masks_of(&mut self, first: usize, counted: &[LocalId]) -> Made<Masks> {
        let fields = u32::try_from(first + counted.len()).map_err(|_| Problem::TooLarge)?;
        let groups =
            usize::try_from(asterion_abi::mask_words(fields)).map_err(|_| Problem::TooLarge)?;
        let mut offsets = Vec::with_capacity(groups);
        for group in 0..groups {
            let start =
                HEADER_MASKED + u32::try_from(group).map_err(|_| Problem::TooLarge)? * MASKED;
            offsets.push(asterion_abi::mask_offset(fields, start).ok_or(Problem::TooLarge)?);
        }
        let mut head_bits = 0_u64;
        let mut extra_bits = vec![0_u64; groups];
        let mut unknown = Vec::new();
        for position in first..first + counted.len() {
            let field = u32::try_from(position).map_err(|_| Problem::TooLarge)?;
            let local = counted
                .get(position - first)
                .copied()
                .ok_or(Problem::TooLarge)?;
            match self.class(local)? {
                Class::Number => {}
                Class::Object => Self::mark_known(field, &mut head_bits, &mut extra_bits)?,
                class @ Class::Unknown { .. } => unknown.push((field, class)),
            }
        }
        let mut head_runtime = None;
        let mut extra_runtime: Vec<Option<Value>> = (0..groups).map(|_| None).collect();
        for (field, class) in unknown {
            let bit = self.is_object_of(class)?;
            if field < HEADER_MASKED {
                let bit = self.builder.ins().ishl_imm(bit, i64::from(28 + field));
                head_runtime = Some(match head_runtime {
                    Some(old) => self.builder.ins().bor(old, bit),
                    None => bit,
                });
            } else {
                let rest = field - HEADER_MASKED;
                let group = usize::try_from(rest / MASKED).map_err(|_| Problem::TooLarge)?;
                let bit = self.builder.ins().ishl_imm(bit, i64::from(rest % MASKED));
                let slot = extra_runtime.get_mut(group).ok_or(Problem::TooLarge)?;
                *slot = Some(match *slot {
                    Some(old) => self.builder.ins().bor(old, bit),
                    None => bit,
                });
            }
        }
        let head = self.mask_value(head_runtime, head_bits);
        let mut extras = Vec::with_capacity(groups);
        for (group, offset) in offsets.into_iter().enumerate() {
            let bits = extra_bits.get(group).copied().unwrap_or(0);
            let runtime = extra_runtime.get_mut(group).and_then(Option::take);
            let value = self.mask_value(runtime, bits);
            extras.push(Mask { value, offset });
        }
        Ok(Masks { head, extras })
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
        let wide = count > MAX_FIELDS;
        let bytes = asterion_abi::bytes_of(count) | if wide { WIDE_ALLOC } else { 0 };
        let bytes = self.builder.ins().iconst(I64, bytes.cast_signed());
        let object = self.runtime(RuntimeFunction::Alloc, &[bytes])?;
        let shape = Shape {
            kind,
            tag,
            fields: count,
        };
        if wide {
            let legacy = self
                .builder
                .ins()
                .iconst(I64, shape.legacy_word().cast_signed());
            self.builder
                .ins()
                .store(function::trusted(), legacy, object, -8);
        }
        let Masks { head, extras } = self.masks_of(values.len() - counted.len(), counted)?;
        let base = if wide {
            asterion_abi::wide_header_word(shape, 0)
        } else {
            asterion_abi::header_word(shape, 0)
        };
        let header = self.builder.ins().iconst(I64, base.cast_signed());
        let header = self.builder.ins().bor(header, head);
        let one = self.builder.ins().iconst(I64, 1_i64 << 32);
        let header = self.builder.ins().bor(header, one);
        self.builder
            .ins()
            .store(function::trusted(), header, object, HEADER);
        for mask in extras {
            self.builder
                .ins()
                .store(function::trusted(), mask.value, object, mask.offset);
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
        let count = u64::try_from(elements.len()).map_err(|_| Problem::TooLarge)?;
        let length = i64::try_from(count).map_err(|_| Problem::TooLarge)?;
        let objects = match elements.first() {
            Some(first) => self.is_object(*first)?,
            None => self.builder.ins().iconst(I64, 0),
        };
        // The array, and the words of its elements, which follow its header (`OWN_ELEMENTS`).
        let head = u64::from(OWN_ELEMENTS.unsigned_abs());
        let stride = u64::from(WORD.unsigned_abs());
        let bytes = count
            .checked_mul(stride)
            .and_then(|size| size.checked_add(head))
            .ok_or(Problem::TooLarge)?;
        let bytes = i64::try_from(bytes).map_err(|_| Problem::TooLarge)?;
        let bytes = self.builder.ins().iconst(I64, bytes);
        let array = self.runtime(RuntimeFunction::Alloc, &[bytes])?;
        let header = Kind::Numbers.code().cast_signed() | (1_i64 << 32);
        let header = self.builder.ins().bor_imm(objects, header);
        self.builder
            .ins()
            .store(function::trusted(), header, array, HEADER);
        let shape =
            Kind::Numbers.code().cast_signed() | length.checked_shl(32).ok_or(Problem::TooLarge)?;
        let shape = self.builder.ins().bor_imm(objects, shape);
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
