//! The objects that one holds, and those that are left to visit while a value is shared.

use std::mem::MaybeUninit;

use asterion_abi::{HANDLERS, HEADER_MASKED, MASKED, MOST_REFERENCES, Shape};

use crate::objects::header;
use crate::{checks, memory, objects};

/// How many objects `Left` keeps on the stack before it needs memory of its own.
const NEAR: usize = 16;

/// The objects that are left to visit, the last one first. The first `NEAR` are on the stack, so
/// that sharing an ordinary value needs no memory.
pub(crate) struct Left {
    near: [MaybeUninit<u64>; NEAR],
    /// How many of `near` are used.
    used: usize,
    /// The objects that came while `near` was full, after those in it.
    far: Vec<u64>,
}

impl Left {
    pub(crate) const fn new() -> Left {
        Left {
            near: [MaybeUninit::uninit(); NEAR],
            used: 0,
            far: Vec::new(),
        }
    }

    #[inline]
    pub(crate) fn push(&mut self, object: u64) {
        if self.far.is_empty()
            && let Some(slot) = self.near.get_mut(self.used)
        {
            slot.write(object);
            self.used += 1;
            return;
        }
        self.far.push(object);
    }

    #[inline]
    pub(crate) fn pop(&mut self) -> Option<u64> {
        if let Some(object) = self.far.pop() {
            return Some(object);
        }
        self.used = self.used.checked_sub(1)?;
        let slot = self.near.get(self.used)?;
        // SAFETY: only the places below `used` were written by `push`, and each is read once.
        Some(unsafe { slot.assume_init_read() })
    }
}

/// Whether an object has only its memory to let go of, given its header word.
#[inline]
pub(crate) fn holds_nothing_with(object: u64, header_word: u64) -> bool {
    match asterion_abi::header_kind(header_word) {
        1 | 2 => !header::is_marked_any_with(
            object,
            header_word,
            asterion_abi::header_fields(header_word),
        ),
        3 => true,
        4 | 5 => objects::array_holds_nothing(object),
        // Wide objects have their shape before the header; runtime objects let go of what they
        // hold elsewhere.
        _ => false,
    }
}

/// The bits of the mask word for a group of fields that stand for fields of the object.
#[inline]
fn first_mask(fields: u32) -> u64 {
    u64::MAX
        .checked_shr(MASKED.saturating_sub(fields))
        .unwrap_or(0)
}

/// Gives `visit` each object that an object of fields or a closure with this header word holds.
#[inline]
pub(crate) fn visit_fields_header(
    object: u64,
    header: u64,
    fields: u32,
    mut visit: impl FnMut(u64),
) {
    let head_fields = fields.min(HEADER_MASKED);
    let mut mask = (header >> 28) & ((1_u64 << head_fields) - 1);
    while mask != 0 {
        let field = mask.trailing_zeros();
        let inner = objects::field(object, field);
        if inner != 0 {
            visit(inner);
        }
        mask &= mask - 1;
    }
    if fields <= HEADER_MASKED {
        return;
    }
    let rest = fields - HEADER_MASKED;
    for group in 0..rest.div_ceil(MASKED) {
        let start = HEADER_MASKED + group * MASKED;
        let remaining = rest.saturating_sub(group * MASKED);
        let Some(offset) = asterion_abi::mask_offset(fields, start) else {
            continue;
        };
        let mut mask = memory::read_atomic(object, offset) & first_mask(remaining);
        while mask != 0 {
            let field = start + mask.trailing_zeros();
            let inner = objects::field(object, field);
            if inner != 0 {
                visit(inner);
            }
            mask &= mask - 1;
        }
    }
}

/// Gives `visit` each object that `object` holds, whose shape is `shape`: from its first field or
/// element to its last. Whoever frees an array asks `parts::part_is_gone` before this.
#[inline]
pub(crate) fn visit_objects(object: u64, shape: Shape, mut visit: impl FnMut(u64)) {
    match shape.kind {
        asterion_abi::Kind::Fields | asterion_abi::Kind::Closure => {
            let fields = shape.fields;
            let head_fields = fields.min(HEADER_MASKED);
            let head = memory::read_header(object);
            let bits = u32::try_from((head >> 28) & 0xf).unwrap_or(0);
            let mut mask = u64::from(bits & ((1_u32 << head_fields) - 1));
            while mask != 0 {
                let field = mask.trailing_zeros();
                let inner = objects::field(object, field);
                if inner != 0 {
                    visit(inner);
                }
                mask &= mask - 1;
            }
            let rest = fields.saturating_sub(HEADER_MASKED);
            for group in 0..asterion_abi::mask_words(fields) {
                let start = HEADER_MASKED + group * MASKED;
                let remaining = rest.saturating_sub(group * MASKED);
                let Some(offset) = asterion_abi::mask_offset(fields, start) else {
                    continue;
                };
                let mut mask = memory::read_atomic(object, offset) & first_mask(remaining);
                while mask != 0 {
                    let field = start + mask.trailing_zeros();
                    let inner = objects::field(object, field);
                    if inner != 0 {
                        visit(inner);
                    }
                    mask &= mask - 1;
                }
            }
        }
        // Also an array of numbers can hold an object: a part of another one holds that one.
        asterion_abi::Kind::Objects | asterion_abi::Kind::Numbers => {
            objects::each_held(object, |inner| {
                if inner != 0 {
                    visit(inner);
                }
            });
        }
        asterion_abi::Kind::Text | asterion_abi::Kind::Native => {}
    }
}

/// Gives `visit` the handlers that an object of handlers does not count (`HANDLERS`).
#[inline]
pub(crate) fn visit_handlers(object: u64, shape: Shape, mut visit: impl FnMut(u64)) {
    if shape.kind != asterion_abi::Kind::Fields || shape.tag != HANDLERS {
        return;
    }
    for field in 0..shape.fields {
        let handlers = objects::field(object, field);
        if handlers != 0 && !objects::is_marked(object, shape.fields, field) {
            visit(handlers);
        }
    }
}

/// Marks an object and everything that it holds as shared by tasks that may run at the same time,
/// so that their counts change atomically from now on: a count of `-n` is `n` references (the
/// scheme of Lean 4, decision 0027). Stops at objects that are static or marked already. Only the
/// task that owns the object may call this, before others can reach it.
pub fn share(object: u64) {
    if !becomes_shared(object) {
        return;
    }
    let mut left = Left::new();
    let mut next = Some(object);
    while let Some(object) = next {
        let Some(shape) = header::shape(object) else {
            next = left.pop();
            continue;
        };
        let mut visit = |inner| {
            if becomes_shared(inner) {
                left.push(inner);
            }
        };
        visit_objects(object, shape, &mut visit);
        visit_handlers(object, shape, &mut visit);
        next = left.pop();
    }
}

/// Marks an object as shared. False if it was already, or if it is static.
fn becomes_shared(object: u64) -> bool {
    objects::check(object);
    let count = objects::count(object);
    if count > 0 {
        if count == MOST_REFERENCES {
            memory::write_count(object, -2_147_483_648);
        } else {
            memory::write_count(object, -count);
        }
    }
    count > 0
}

/// Makes an object and everything that it holds static.
pub fn make_static(object: u64) {
    let mut left = Left::new();
    left.push(object);
    while let Some(object) = left.pop() {
        if objects::count(object) == 0 {
            continue;
        }
        objects::check(object);
        memory::write_count(object, 0);
        checks::count_alive(-1);
        if let Some(shape) = header::shape(object) {
            visit_objects(object, shape, |inner| {
                left.push(inner);
            });
        }
    }
}
