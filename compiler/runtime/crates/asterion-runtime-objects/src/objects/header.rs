//! Reading and writing the header word of an object: its count, its kind, its variant, its number
//! of fields, and the mask of its first four fields.

use std::sync::atomic::Ordering;

use asterion_abi::{HEADER, HEADER_MASKED, Kind, MAX_FIELDS, SHAPE, Shape};

use crate::memory;

/// The shape of an object: its kind, variant, and number of fields (or room for text and arrays).
#[must_use]
#[inline]
pub fn shape(object: u64) -> Option<Shape> {
    let header = memory::read(object, HEADER);
    let code = asterion_abi::header_kind(header);
    if code == 0 {
        return None;
    }
    if code == 7 {
        return Shape::from_legacy(memory::read(object, -8));
    }
    match Kind::from_code(code)? {
        kind @ (Kind::Fields | Kind::Closure | Kind::Native) => Some(Shape {
            kind,
            tag: asterion_abi::header_tag(header),
            fields: asterion_abi::header_fields(header),
        }),
        Kind::Text | Kind::Numbers | Kind::Objects => {
            Shape::from_legacy(memory::read(object, SHAPE))
        }
    }
}

/// The kind of an object.
#[must_use]
#[inline]
pub fn kind(object: u64) -> Option<Kind> {
    shape(object).map(|shape| shape.kind)
}

/// The position of the variant of an object.
#[must_use]
#[inline]
pub fn tag(object: u64) -> u16 {
    let header = memory::read(object, HEADER);
    match header & 7 {
        1 | 2 | 6 => asterion_abi::header_tag(header),
        7 => Shape::from_legacy(memory::read(object, -8)).map_or(0, |shape| shape.tag),
        3..=5 => Shape::from_legacy(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag),
        _ => 0,
    }
}

/// The number of fields of an object, or the room of text or an array.
#[must_use]
#[inline]
pub(crate) fn fields(object: u64) -> u32 {
    let header = memory::read(object, HEADER);
    match header & 7 {
        1 | 2 | 6 => u32::try_from((header >> 19) & 0x1ff).unwrap_or(0),
        7 => Shape::from_legacy(memory::read(object, -8)).map_or(0, |shape| shape.fields),
        3..=5 => Shape::from_legacy(memory::read(object, SHAPE)).map_or(0, |shape| shape.fields),
        _ => 0,
    }
}

/// Whether field `field` is marked as holding an object, in the mask of an object with `fields`
/// fields.
#[must_use]
#[inline]
pub fn is_marked(object: u64, fields: u32, field: u32) -> bool {
    asterion_abi::mask_offset(fields, field).is_some_and(|offset| {
        memory::read(object, offset) & (1 << asterion_abi::mask_bit(field)) != 0
    })
}

/// The first mask word of a mask that has the bits of an object's fields.
#[must_use]
#[inline]
pub(crate) fn head_mask(mask: u64) -> u32 {
    u32::try_from(mask & ((1_u64 << HEADER_MASKED) - 1)).unwrap_or(0)
}

/// Writes the header of a new object with count 1, the shape, the first mask bits in the header,
/// and any further mask words after its fields. A wide object gets its full shape word before the
/// header. Gives back whether the object is wide.
#[inline]
pub fn write(object: u64, shape: Shape, mask: u64) {
    let wide = shape.fields > MAX_FIELDS;
    if wide {
        memory::write(object, -8, shape.legacy_word());
    }
    let word = if wide {
        asterion_abi::wide_header_word(shape, head_mask(mask))
    } else {
        asterion_abi::header_word(shape, head_mask(mask))
    };
    memory::write(object, HEADER, asterion_abi::with_count(word, 1));
    write_extra_masks(object, shape.fields, mask >> 4);
}

/// Writes the mask words after the fields of an object with `fields` fields. `mask` has the bits
/// that start at field 4: bit `i` stands for field `4 + i`.
pub(crate) fn write_extra_masks(object: u64, fields: u32, mut mask: u64) {
    if fields <= HEADER_MASKED {
        return;
    }
    for group in 0..asterion_abi::mask_words(fields) {
        let start = HEADER_MASKED + group * asterion_abi::MASKED;
        if let Some(offset) = asterion_abi::mask_offset(fields, start) {
            let word = if group == 0 { mask } else { 0 };
            memory::write(object, offset, word);
        }
        mask = 0;
    }
}

/// Writes the header of an array or text object: its count and its kind.
#[inline]
pub fn write_plain_header(object: u64, kind: Kind, count: i64) {
    memory::write(object, HEADER, asterion_abi::with_count(kind.code(), count));
}

/// Changes the kind in the header of an array or text object, keeping its count.
#[inline]
pub fn set_kind(object: u64, kind: Kind) {
    let word = memory::read(object, HEADER);
    memory::write(object, HEADER, (word & !0x7) | kind.code());
}

/// The address of the word before an object if it is wide, otherwise the object itself: where the
/// allocator's block starts.
#[must_use]
#[inline]
pub(crate) fn block_start(object: u64) -> u64 {
    if asterion_abi::header_kind(memory::read(object, HEADER)) == 7 {
        object.wrapping_sub(8)
    } else {
        object
    }
}

/// Whether any mask bit is set, given the header word of the object.
#[must_use]
#[inline]
pub(crate) fn is_marked_any_with(object: u64, header: u64, fields: u32) -> bool {
    let head_fields = fields.min(HEADER_MASKED);
    let head_bits = u32::try_from((header >> 28) & 0xf).unwrap_or(0);
    if head_bits & ((1_u32 << head_fields) - 1) != 0 {
        return true;
    }
    if fields <= HEADER_MASKED {
        return false;
    }
    for group in 0..asterion_abi::mask_words(fields) {
        let start = HEADER_MASKED + group * asterion_abi::MASKED;
        if let Some(offset) = asterion_abi::mask_offset(fields, start)
            && memory::read(object, offset) != 0
        {
            return true;
        }
    }
    false
}

/// The mask of an object as one number over its first 64 fields: bit `i` stands for field `i`.
/// Objects that share this mask keep at most 64 fields.
#[must_use]
#[inline]
pub fn mask(object: u64) -> u64 {
    let header = memory::read(object, HEADER);
    let low = (header >> 28) & 0xf;
    let fields = match header & 7 {
        1 | 2 | 6 => u32::try_from((header >> 19) & 0x1ff).unwrap_or(0),
        _ => fields_from_legacy(object, header),
    };
    if fields <= HEADER_MASKED {
        return low & ((1_u64 << fields) - 1);
    }
    let offset = asterion_abi::mask_offset(fields, HEADER_MASKED).unwrap_or(HEADER);
    low | memory::read(object, offset).wrapping_shl(HEADER_MASKED.saturating_mul(1))
}

fn fields_from_legacy(object: u64, header: u64) -> u32 {
    let shape = if header & 7 == 7 {
        memory::read(object, -8)
    } else {
        memory::read(object, SHAPE)
    };
    Shape::from_legacy(shape).map_or(0, |shape| shape.fields)
}

/// Writes the mask of an object as one number over its first 64 fields, where bit `i` stands for
/// field `i`.
#[inline]
pub fn set_mask(object: u64, mask: u64) {
    let header = memory::read(object, HEADER);
    let fields = match header & 7 {
        1 | 2 | 6 => u32::try_from((header >> 19) & 0x1ff).unwrap_or(0),
        _ => fields_from_legacy(object, header),
    };
    let low = mask & ((1_u64 << HEADER_MASKED) - 1);
    memory::write(object, HEADER, (header & !(0xf_u64 << 28)) | (low << 28));
    if fields <= HEADER_MASKED {
        return;
    }
    for group in 0..asterion_abi::mask_words(fields) {
        let start = HEADER_MASKED + group * asterion_abi::MASKED;
        let offset = asterion_abi::mask_offset(fields, start).unwrap_or(HEADER);
        let word = if group == 0 { mask >> HEADER_MASKED } else { 0 };
        memory::write(object, offset, word);
    }
}

/// Changes the shape of an object with the same fields, keeping its count and its mask.
#[inline]
pub fn set_shape(object: u64, shape: Shape) {
    let header = memory::read(object, HEADER);
    let mask = u32::try_from((header >> 28) & 0xf).unwrap_or(0);
    let wide = shape.fields > MAX_FIELDS;
    if wide {
        memory::write(object, -8, shape.legacy_word());
    }
    let word = if wide {
        asterion_abi::wide_header_word(shape, mask)
    } else {
        asterion_abi::header_word(shape, mask)
    };
    memory::write(object, HEADER, (header & 0xffff_ffff_0000_0000) | word);
}

/// Sets the bit of field `field` in the mask of an object with `fields` fields, keeping its count
/// and its other bits. Tasks that share the object change the header word with one atomic step.
#[inline]
pub fn set_mark(object: u64, fields: u32, field: u32) {
    let bit = 1_u64 << asterion_abi::mask_bit(field);
    let Some(offset) = asterion_abi::mask_offset(fields, field) else {
        return;
    };
    let header = memory::atomic_header(object);
    let word = header.load(Ordering::Relaxed);
    if asterion_abi::header_count(word) > 0 {
        if offset == HEADER {
            memory::write(object, HEADER, word | bit);
        } else {
            memory::write(object, offset, memory::read(object, offset) | bit);
        }
        return;
    }
    if offset == HEADER {
        let mut current = word;
        loop {
            match header.compare_exchange_weak(
                current,
                current | bit,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return,
                Err(other) => current = other,
            }
        }
    }
    let place = memory::atomic_word(object, offset);
    let mut current = place.load(Ordering::Relaxed);
    loop {
        match place.compare_exchange_weak(
            current,
            current | bit,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => return,
            Err(other) => current = other,
        }
    }
}
