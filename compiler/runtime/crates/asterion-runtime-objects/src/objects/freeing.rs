//! Freeing the objects of one value without the check, and the objects that they hold.

use std::mem::MaybeUninit;

use asterion_abi::{HEADER_MASKED, Kind, MASKED, Shape};

use crate::left;
use crate::memory;
use crate::objects::{arrays, parts};

use super::release::{native_freed, take_last};
use super::{each_held, field};

/// How many pending objects are kept on the stack before the rest go to a vector.
const NEAR: usize = 32;

/// An object that nobody has a reference to and that is not freed yet, with the header word that
/// says how to let go of what it holds.
#[derive(Clone, Copy)]
struct Pending {
    object: u64,
    header: u64,
}

/// A small stack of pending objects, the last one first, with the first in `near` and the rest
/// in a vector.
struct Stack {
    /// The first [`NEAR`] places, which belong to the caller of [`release_unchecked_last`].
    near: *mut Pending,
    used: usize,
    far: Vec<Pending>,
}

impl Stack {
    /// A stack whose first places are at `near`.
    fn new(near: *mut Pending) -> Stack {
        Stack {
            near,
            used: 0,
            far: Vec::new(),
        }
    }

    #[inline]
    fn push(&mut self, object: u64, header: u64) {
        let pending = Pending { object, header };
        if self.far.is_empty() && self.used < NEAR {
            let slot = self.near.wrapping_add(self.used);
            // SAFETY: `used` is below the places of `near`, which the caller keeps alive.
            unsafe { slot.write(pending) };
            self.used += 1;
        } else {
            self.push_far(pending);
        }
    }

    /// Puts a pending object in the vector, when the places on the stack are full.
    #[cold]
    #[inline(never)]
    fn push_far(&mut self, pending: Pending) {
        self.far.push(pending);
    }

    #[inline]
    fn pop(&mut self) -> Option<Pending> {
        if let Some(pending) = self.far.pop() {
            return Some(pending);
        }
        self.used = self.used.checked_sub(1)?;
        let slot = self.near.wrapping_add(self.used);
        // SAFETY: `used` was written by `push` and is read only once.
        Some(unsafe { slot.read() })
    }

    /// Lets go of a reference to an object, which comes to the others if that was the last one.
    #[inline]
    fn let_go(&mut self, object: u64) {
        if object == 0 {
            return;
        }
        let header = take_last(object);
        if header != 0 {
            self.push(object, header);
        }
    }
}

/// The bits of a mask word for a group of fields that stand for fields of the object.
#[inline]
fn first_mask(fields: u32) -> u64 {
    u64::MAX
        .checked_shr(MASKED.saturating_sub(fields))
        .unwrap_or(0)
}

/// Lets go of what a wide object holds.
#[cold]
#[inline(never)]
fn let_go_wide(object: u64, head_mask: u32, stack: &mut Stack) {
    let Some(shape) = Shape::from_legacy(memory::read_atomic(object, -8)) else {
        return;
    };
    let kind = shape.kind;
    if matches!(kind, Kind::Numbers | Kind::Objects) {
        parts::part_is_gone(object, |inner| stack.let_go(inner));
    }
    match kind {
        Kind::Fields | Kind::Closure => {
            let head_fields = shape.fields.min(HEADER_MASKED);
            let mut mask = u64::from(head_mask) & ((1_u64 << head_fields) - 1);
            while mask != 0 {
                let position = mask.trailing_zeros();
                mask &= mask - 1;
                stack.let_go(field(object, position));
            }
            if shape.fields > HEADER_MASKED {
                let rest = shape.fields - HEADER_MASKED;
                let groups = asterion_abi::mask_words(shape.fields);
                for group in 0..groups {
                    let start = HEADER_MASKED + group * MASKED;
                    let remaining = rest.saturating_sub(group * MASKED);
                    let Some(offset) = asterion_abi::mask_offset(shape.fields, start) else {
                        continue;
                    };
                    let mut mask = memory::read_atomic(object, offset) & first_mask(remaining);
                    while mask != 0 {
                        let position = start + mask.trailing_zeros();
                        mask &= mask - 1;
                        stack.let_go(field(object, position));
                    }
                }
            }
        }
        Kind::Numbers | Kind::Objects => each_held(object, |inner| stack.let_go(inner)),
        Kind::Text | Kind::Native => {}
    }
    match kind {
        Kind::Native => native_freed(object),
        Kind::Numbers => arrays::wipe_secret(object),
        Kind::Fields | Kind::Closure | Kind::Text | Kind::Objects => {}
    }
}

/// Lets go of what an array holds, before its memory is freed.
#[inline]
fn let_go_array(object: u64, code: u64, stack: &mut Stack) {
    let shape = arrays::shape(object);
    if code == 5
        && shape & (arrays::PART | arrays::TAKEN) == 0
        && shape & 0xff == Kind::Objects.code()
    {
        let elements = arrays::elements(object);
        let used = arrays::length(object);
        for position in 0..used {
            stack.let_go(memory::read(
                elements.wrapping_add(position.wrapping_mul(8)),
                0,
            ));
        }
        return;
    }
    if code == 4 && shape & (arrays::PART | arrays::SECRET) == 0 {
        return;
    }
    let_go_array_slow(object, code, shape, stack);
}

/// Lets go of what an array with parts, free places, or secrecy holds.
#[inline(never)]
fn let_go_array_slow(object: u64, code: u64, shape: u64, stack: &mut Stack) {
    if shape & arrays::PART != 0 {
        parts::part_is_gone(object, |inner| stack.let_go(inner));
    }
    each_held(object, |inner| stack.let_go(inner));
    if code == 4 {
        arrays::wipe_secret(object);
    }
}

/// Lets go of the objects in the fields of an object with more than four fields.
#[cold]
#[inline(never)]
fn let_go_many_fields(object: u64, header: u64, fields: u32, stack: &mut Stack) {
    let head_fields = fields.min(HEADER_MASKED);
    let mut mask = u64::from(asterion_abi::header_mask(header)) & ((1_u64 << head_fields) - 1);
    while mask != 0 {
        let position = mask.trailing_zeros();
        mask &= mask - 1;
        stack.let_go(field(object, position));
    }
    let rest = fields - HEADER_MASKED;
    for group in 0..asterion_abi::mask_words(fields) {
        let start = HEADER_MASKED + group * MASKED;
        let remaining = rest.saturating_sub(group * MASKED);
        let Some(offset) = asterion_abi::mask_offset(fields, start) else {
            continue;
        };
        let mut mask = memory::read_atomic(object, offset) & first_mask(remaining);
        while mask != 0 {
            let position = start + mask.trailing_zeros();
            mask &= mask - 1;
            stack.let_go(field(object, position));
        }
    }
}

/// Frees an object whose reference was the last one, and then what it holds.
fn let_go_of_object(object: u64, header: u64, stack: &mut Stack, free: &impl Fn(*mut u8)) {
    let code = header & 7;
    match code {
        1 | 2 => {
            let fields = asterion_abi::header_fields(header);
            if fields <= HEADER_MASKED {
                let mut mask =
                    u64::from(asterion_abi::header_mask(header)) & ((1_u64 << fields) - 1);
                while mask != 0 {
                    let position = mask.trailing_zeros();
                    mask &= mask - 1;
                    stack.let_go(field(object, position));
                }
            } else {
                let_go_many_fields(object, header, fields, stack);
            }
        }
        3 => {}
        4 | 5 => let_go_array(object, code, stack),
        6 => native_freed(object),
        7 => {
            let mask = u32::try_from((header >> 28) & 0xf).unwrap_or(0);
            let_go_wide(object, mask, stack);
        }
        _ => {}
    }
    let block = if code == 7 {
        object.wrapping_sub(8)
    } else {
        object
    };
    free(memory::pointer(block));
}

/// `release` of an object whose reference was the last one: the same objects are freed, in the
/// same order, but what is checked or counted for the check is left out, and only the fields that
/// hold objects are visited.
#[inline(never)]
pub(super) fn release_unchecked_last<F: Fn(*mut u8)>(object: u64, header: u64, free: F) {
    let mut near: MaybeUninit<[Pending; NEAR]> = MaybeUninit::uninit();
    let mut stack = Stack::new(near.as_mut_ptr().cast::<Pending>());
    stack.push(object, header);
    while let Some(pending) = stack.pop() {
        let_go_of_object(pending.object, pending.header, &mut stack, &free);
    }
}

/// What happens to an object before its memory is freed. `let_go` gets each object that it has a reference to.
#[inline]
pub(super) fn let_go_of_held(object: u64, let_go: impl FnMut(u64)) {
    let header = memory::read_header(object);
    let_go_of_held_header(object, header, let_go);
}

/// The same, given the header word of the object. An object of fields or a closure, which is
/// nearly all of them, is visited without reading its header again or making a shape.
#[inline]
fn let_go_of_held_header(object: u64, header: u64, mut let_go: impl FnMut(u64)) {
    match header & 7 {
        1 | 2 => {
            let fields = u32::try_from((header >> 19) & 0x1ff).unwrap_or(0);
            left::visit_fields_header(object, header, fields, &mut let_go);
        }
        4 | 5 => {
            // While the part still has its reference to the array with the elements.
            parts::part_is_gone(object, &mut let_go);
            each_held(object, let_go);
            if header & 7 == 4 {
                arrays::wipe_secret(object);
            }
        }
        6 => native_freed(object),
        7 => {
            let Some(shape) = Shape::from_legacy(memory::read_atomic(object, -8)) else {
                return;
            };
            let kind = shape.kind;
            if matches!(kind, Kind::Numbers | Kind::Objects) {
                parts::part_is_gone(object, &mut let_go);
            }
            left::visit_objects(object, shape, let_go);
            match kind {
                Kind::Native => native_freed(object),
                Kind::Numbers => arrays::wipe_secret(object),
                Kind::Fields | Kind::Closure | Kind::Text | Kind::Objects => {}
            }
        }
        _ => {}
    }
}
