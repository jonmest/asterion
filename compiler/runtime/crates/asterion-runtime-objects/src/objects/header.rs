//! Reading and writing the header word of an object: its count, its kind, its variant, its number
//! of fields, and the mask of its first four fields.

use std::sync::atomic::Ordering;

use asterion_abi::{HEADER, HEADER_MASKED, Kind, MASKED, MAX_FIELDS, SHAPE, Shape, WORD};

use crate::memory;

/// The offset of the mask word that follows the fields of a compact object.
#[inline]
fn mask_after_fields(fields: u32) -> i32 {
    let word = i32::try_from(fields.saturating_add(1)).unwrap_or(HEADER);
    word.saturating_mul(WORD)
}

/// The shape of an object: its kind, variant, and number of fields (or room for text and arrays).
#[must_use]
#[inline]
pub fn shape(object: u64) -> Option<Shape> {
    let header = memory::read(object, HEADER);
    let code = header & 7;
    match code {
        1 | 2 | 6 => compact_shape(header, code),
        0 => None,
        _ => shape_slow(object, code),
    }
}

/// The shape of an object of fields, a closure, or the runtime library, whose code is in the
/// header.
#[inline]
fn compact_shape(header: u64, code: u64) -> Option<Shape> {
    Some(Shape {
        kind: Kind::from_code(code)?,
        tag: asterion_abi::header_tag(header),
        fields: asterion_abi::header_fields(header),
    })
}

/// The shape of text, an array, or a wide object, whose shape word is beside the header.
#[cold]
#[inline(never)]
fn shape_slow(object: u64, code: u64) -> Option<Shape> {
    let offset = if code == 7 { -8 } else { SHAPE };
    Shape::from_legacy(memory::read(object, offset))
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
        code => tag_slow(object, code),
    }
}

/// The variant of an object whose header does not hold it.
#[cold]
#[inline(never)]
fn tag_slow(object: u64, code: u64) -> u16 {
    let offset = if code == 7 { -8 } else { SHAPE };
    Shape::from_legacy(memory::read(object, offset)).map_or(0, |shape| shape.tag)
}

/// The number of fields of an object, or the room of text or an array.
#[must_use]
#[inline]
pub(crate) fn fields(object: u64) -> u32 {
    let header = memory::read(object, HEADER);
    match header & 7 {
        1 | 2 | 6 => asterion_abi::header_fields(header),
        code => fields_slow(object, code),
    }
}

/// The number of fields of an object whose header does not hold it.
#[cold]
#[inline(never)]
fn fields_slow(object: u64, code: u64) -> u32 {
    let offset = if code == 7 { -8 } else { SHAPE };
    Shape::from_legacy(memory::read(object, offset)).map_or(0, |shape| shape.fields)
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
    if shape.fields > MAX_FIELDS {
        write_wide(object, shape, mask);
        return;
    }
    let head = head_mask(mask);
    let word = asterion_abi::header_word(shape, head) | (1_u64 << 32);
    memory::write(object, HEADER, word);
    let fields = shape.fields;
    if fields <= HEADER_MASKED {
        return;
    }
    let rest = mask >> HEADER_MASKED;
    if fields <= HEADER_MASKED + MASKED {
        memory::write(object, mask_after_fields(fields), rest);
    } else {
        write_extra_masks(object, fields, rest);
    }
}

/// Writes the header of a new wide object, with its full shape before the header.
#[cold]
#[inline(never)]
fn write_wide(object: u64, shape: Shape, mask: u64) {
    memory::write(object, -8, shape.legacy_word());
    let word = asterion_abi::wide_header_word(shape, head_mask(mask)) | (1_u64 << 32);
    memory::write(object, HEADER, word);
    write_extra_masks(object, shape.fields, mask >> HEADER_MASKED);
}

/// Writes the mask words after the fields of an object with `fields` fields. `mask` has the bits
/// that start at field 4: bit `i` stands for field `4 + i`.
#[cold]
#[inline(never)]
fn write_extra_masks(object: u64, fields: u32, mask: u64) {
    for group in 0..asterion_abi::mask_words(fields) {
        let start = HEADER_MASKED + group * MASKED;
        let offset = asterion_abi::mask_offset(fields, start).unwrap_or(HEADER);
        let word = if group == 0 { mask } else { 0 };
        memory::write(object, offset, word);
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

/// Whether an object is of fields with this many fields, whose shape is in its header.
#[must_use]
#[inline]
pub fn is_fields_with(object: u64, fields: u32) -> bool {
    let header = memory::read(object, HEADER);
    header & 7 == Kind::Fields.code() && asterion_abi::header_fields(header) == fields
}

/// The variant of an object whose shape is in its header.
#[must_use]
#[inline]
pub fn compact_tag(object: u64) -> u16 {
    asterion_abi::header_tag(memory::read(object, HEADER))
}

/// Changes the variant in the header of an object that keeps its shape there, keeping its other
/// bits.
#[inline]
pub fn set_compact_tag(object: u64, tag: u16) {
    let header = memory::read(object, HEADER);
    let bits = u64::from(tag) << 3;
    memory::write(object, HEADER, (header & !(0xffff_u64 << 3)) | bits);
}

/// The mask of a compact object with `fields` fields, as one number over its first 64 fields.
#[must_use]
#[inline]
pub fn mask_of_fields(object: u64, fields: u32) -> u64 {
    let header = memory::read(object, HEADER);
    let low = u64::from(asterion_abi::header_mask(header));
    if fields <= HEADER_MASKED {
        return low & ((1_u64 << fields) - 1);
    }
    low | memory::read(object, mask_after_fields(fields)).wrapping_shl(HEADER_MASKED)
}

/// Writes the mask of a compact object with `fields` fields, where bit `i` stands for field `i`.
#[inline]
pub fn set_mask_of_fields(object: u64, fields: u32, mask: u64) {
    let header = memory::read(object, HEADER);
    let low = mask & ((1_u64 << HEADER_MASKED) - 1);
    memory::write(object, HEADER, (header & !(0xf_u64 << 28)) | (low << 28));
    if fields <= HEADER_MASKED {
        return;
    }
    let rest = mask >> HEADER_MASKED;
    if fields <= HEADER_MASKED + MASKED {
        memory::write(object, mask_after_fields(fields), rest);
    } else {
        write_extra_masks(object, fields, rest);
    }
}

/// Whether field `field` is marked, in a compact object with `fields` fields.
#[must_use]
#[inline]
pub fn is_marked_of_fields(object: u64, fields: u32, field: u32) -> bool {
    if field < HEADER_MASKED {
        return asterion_abi::header_mask(memory::read(object, HEADER)) >> field & 1 != 0;
    }
    if field < HEADER_MASKED + MASKED {
        let word = memory::read(object, mask_after_fields(fields));
        return word >> (field - HEADER_MASKED) & 1 != 0;
    }
    is_marked(object, fields, field)
}

/// Sets the bit of field `field` in the mask of a compact object, and says whether tasks share it.
#[inline]
pub fn set_mark_compact(object: u64, field: u32) -> bool {
    let header = memory::atomic_header(object);
    let word = header.load(Ordering::Relaxed);
    let shared = asterion_abi::header_count(word) < 0;
    if field < HEADER_MASKED {
        let bit = 1_u64 << (28 + field);
        if asterion_abi::header_count(word) > 0 {
            memory::write(object, HEADER, word | bit);
        } else {
            set_mark_shared(object, HEADER, bit);
        }
        return shared;
    }
    let fields = asterion_abi::header_fields(word);
    if fields > HEADER_MASKED + MASKED || field >= HEADER_MASKED + MASKED {
        set_mark(object, fields, field);
        return shared;
    }
    let offset = mask_after_fields(fields);
    let bit = 1_u64 << (field - HEADER_MASKED);
    if asterion_abi::header_count(word) > 0 {
        memory::write(object, offset, memory::read(object, offset) | bit);
    } else {
        set_mark_shared(object, offset, bit);
    }
    shared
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
    let head = asterion_abi::header_mask(header);
    if fields <= HEADER_MASKED {
        return head & ((1_u32 << fields) - 1) != 0;
    }
    if head != 0 {
        return true;
    }
    if fields <= HEADER_MASKED + MASKED {
        return memory::read(object, mask_after_fields(fields)) != 0;
    }
    is_marked_many(object, fields)
}

/// Whether any mask word after the fields of an object with more than one such word is set.
#[cold]
#[inline(never)]
fn is_marked_many(object: u64, fields: u32) -> bool {
    for group in 0..asterion_abi::mask_words(fields) {
        let start = HEADER_MASKED + group * MASKED;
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
    match header & 7 {
        1 | 2 | 6 => mask_of_header(object, header),
        _ => mask_slow(object, header),
    }
}

/// The mask of an object whose header holds its fields.
#[inline]
fn mask_of_header(object: u64, header: u64) -> u64 {
    let fields = asterion_abi::header_fields(header);
    let low = u64::from(asterion_abi::header_mask(header));
    if fields <= HEADER_MASKED {
        return low & ((1_u64 << fields) - 1);
    }
    low | memory::read(object, mask_after_fields(fields)).wrapping_shl(HEADER_MASKED)
}

/// The mask of text, an array, or a wide object, whose fields are in the shape word beside the
/// header.
#[cold]
#[inline(never)]
fn mask_slow(object: u64, header: u64) -> u64 {
    let fields = fields_from_legacy(object, header & 7);
    let low = u64::from(asterion_abi::header_mask(header));
    if fields <= HEADER_MASKED {
        return low & ((1_u64 << fields) - 1);
    }
    let offset = asterion_abi::mask_offset(fields, HEADER_MASKED).unwrap_or(HEADER);
    low | memory::read(object, offset).wrapping_shl(HEADER_MASKED)
}

/// Writes the mask of an object as one number over its first 64 fields, where bit `i` stands for
/// field `i`.
#[inline]
pub fn set_mask(object: u64, mask: u64) {
    let header = memory::read(object, HEADER);
    match header & 7 {
        1 | 2 | 6 => {
            let fields = asterion_abi::header_fields(header);
            let low = mask & ((1_u64 << HEADER_MASKED) - 1);
            memory::write(object, HEADER, (header & !(0xf_u64 << 28)) | (low << 28));
            if fields <= HEADER_MASKED {
                return;
            }
            if fields <= HEADER_MASKED + MASKED {
                memory::write(object, mask_after_fields(fields), mask >> HEADER_MASKED);
            } else {
                write_extra_masks(object, fields, mask >> HEADER_MASKED);
            }
        }
        _ => set_mask_slow(object, mask),
    }
}

/// Writes the mask of an object whose fields are in the shape word beside the header.
#[cold]
#[inline(never)]
fn set_mask_slow(object: u64, mask: u64) {
    let header = memory::read(object, HEADER);
    let fields = fields_from_legacy(object, header & 7);
    let low = mask & ((1_u64 << HEADER_MASKED) - 1);
    memory::write(object, HEADER, (header & !(0xf_u64 << 28)) | (low << 28));
    if fields <= HEADER_MASKED {
        return;
    }
    let rest = mask >> HEADER_MASKED;
    if fields <= HEADER_MASKED + MASKED {
        memory::write(object, mask_after_fields(fields), rest);
    } else {
        write_extra_masks(object, fields, rest);
    }
}

/// The number of fields of an object whose kind is not one that keeps them in the header.
fn fields_from_legacy(object: u64, code: u64) -> u32 {
    let offset = if code == 7 { -8 } else { SHAPE };
    Shape::from_legacy(memory::read(object, offset)).map_or(0, |shape| shape.fields)
}

/// Changes the shape of an object with the same fields, keeping its count and its mask.
#[inline]
pub fn set_shape(object: u64, shape: Shape) {
    let header = memory::read(object, HEADER);
    let mask = asterion_abi::header_mask(header);
    if shape.fields > MAX_FIELDS {
        set_shape_wide(object, header, shape, mask);
        return;
    }
    let word = asterion_abi::header_word(shape, mask);
    memory::write(object, HEADER, (header & 0xffff_ffff_0000_0000) | word);
}

/// Changes the shape of a wide object, writing its full shape before the header.
#[cold]
#[inline(never)]
fn set_shape_wide(object: u64, header: u64, shape: Shape, mask: u32) {
    memory::write(object, -8, shape.legacy_word());
    let word = asterion_abi::wide_header_word(shape, mask);
    memory::write(object, HEADER, (header & 0xffff_ffff_0000_0000) | word);
}

/// The offset and bit of the mask of field `field` in an object with `fields` fields.
#[inline]
fn mark_place(fields: u32, field: u32) -> Option<(i32, u64)> {
    if field < HEADER_MASKED {
        return Some((HEADER, 1_u64 << (28 + field)));
    }
    let rest = field - HEADER_MASKED;
    let group = rest / MASKED;
    let word = 1_u32.checked_add(fields)?.checked_add(group)?;
    let offset = i32::try_from(word).ok()?.checked_mul(WORD)?;
    Some((offset, 1_u64 << (rest % MASKED)))
}

/// Sets the bit of field `field` in the mask of an object with `fields` fields, keeping its count
/// and its other bits. Tasks that share the object change the header word with one atomic step.
#[inline]
pub fn set_mark(object: u64, fields: u32, field: u32) {
    let Some((offset, bit)) = mark_place(fields, field) else {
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
    set_mark_shared(object, offset, bit);
}

/// Sets a bit of the mask of an object that tasks share, with one atomic step.
#[cold]
#[inline(never)]
fn set_mark_shared(object: u64, offset: i32, bit: u64) {
    let place = if offset == HEADER {
        memory::atomic_header(object)
    } else {
        memory::atomic_word(object, offset)
    };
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
