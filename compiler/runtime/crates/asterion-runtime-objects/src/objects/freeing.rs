//! Freeing the objects of one value without the check, and the objects that they hold.

use std::mem::MaybeUninit;

use asterion_abi::{HEADER, Kind, Shape};

use crate::left;
use crate::memory;
use crate::objects::{arrays, parts};

use super::release::{Children, leaf_from_header, native_freed, take_last};
use super::{each_held, field};

/// The objects that a part of an array lets go of, in the order that it lets go of them.
#[inline(never)]
fn collect_part(object: u64) -> Vec<u64> {
    let mut children = Vec::new();
    parts::part_is_gone(object, |inner| children.push(inner));
    children
}

/// The objects that an object of more than four fields lets go of.
#[inline(never)]
fn collect_fields(object: u64, header: u64, fields: u32) -> Vec<u64> {
    let mut children = Vec::new();
    left::visit_fields_header(object, header, fields, |inner| children.push(inner));
    children
}

/// The objects that a wide object lets go of.
#[inline(never)]
fn collect_wide(object: u64, shape: Shape) -> Vec<u64> {
    let mut children = Vec::new();
    if matches!(shape.kind, Kind::Numbers | Kind::Objects) {
        parts::part_is_gone(object, |inner| children.push(inner));
    }
    left::visit_objects(object, shape, |inner| children.push(inner));
    children
}

/// A small stack of objects to visit, with the first objects on the stack and the rest in a
/// vector.
pub(super) struct Stack {
    near: MaybeUninit<[u64; 16]>,
    used: usize,
    far: Option<Vec<u64>>,
    spilled: bool,
}

impl Stack {
    const fn new() -> Stack {
        Stack {
            near: MaybeUninit::uninit(),
            used: 0,
            far: None,
            spilled: false,
        }
    }

    #[inline]
    pub(super) fn push(&mut self, object: u64) {
        if !self.spilled && self.used < 16 {
            let slot = self.near.as_mut_ptr().cast::<u64>().wrapping_add(self.used);
            // SAFETY: `used` is below the sixteen places of `near`.
            unsafe { slot.write(object) };
            self.used += 1;
        } else {
            self.spilled = true;
            self.far.get_or_insert_with(Vec::new).push(object);
        }
    }

    #[inline]
    fn pop(&mut self) -> Option<u64> {
        if self.spilled {
            if let Some(object) = self.far.as_mut().and_then(Vec::pop) {
                return Some(object);
            }
            self.spilled = false;
        }
        self.used = self.used.checked_sub(1)?;
        let slot = self.near.as_ptr().cast::<u64>().wrapping_add(self.used);
        // SAFETY: `used` was written by `push` and is read only once.
        Some(unsafe { slot.read() })
    }

    #[inline]
    fn let_go(&mut self, object: u64) {
        if take_last(object) != 0 {
            self.push(object);
        }
    }
}

/// Adds a child that became last to `children` while all are leaves, or pushes it on `stack` if
/// some earlier child is not a leaf.
#[inline]
fn add_child<const COUNT: usize>(
    children: &mut Children<COUNT>,
    stack: &mut Stack,
    all_leaves: &mut bool,
    child: u64,
) {
    let header = take_last(child);
    if header == 0 {
        return;
    }
    if *all_leaves && !leaf_from_header(child, header) {
        *all_leaves = false;
        children.flush_into(stack);
    }
    if *all_leaves {
        children.push(child);
    } else {
        stack.push(child);
    }
}

/// Frees `block`, then the leaves in `children` from the last to the first.
#[inline]
fn free_leaves<const COUNT: usize>(
    block: u64,
    children: &mut Children<COUNT>,
    free: &impl Fn(*mut u8),
) {
    free(memory::pointer(block));
    while let Some(child) = children.pop() {
        free(memory::pointer(child));
    }
}

/// Lets go of the fields of an object with fields or a closure, and gives back whether it freed
/// the object itself.
#[inline]
fn release_fields(
    object: u64,
    header: u64,
    block: u64,
    stack: &mut Stack,
    free: &impl Fn(*mut u8),
) -> bool {
    let fields = u32::try_from((header >> 19) & 0x1ff).unwrap_or(0);
    if fields > 4 {
        for child in collect_fields(object, header, fields) {
            stack.let_go(child);
        }
        return false;
    }
    let mut mask = (header >> 28) & ((1_u64 << fields) - 1);
    let mut children = Children::<4>::new();
    let mut all_leaves = true;
    while mask != 0 {
        let position = mask.trailing_zeros();
        let child = field(object, position);
        add_child(&mut children, stack, &mut all_leaves, child);
        mask &= mask - 1;
    }
    if all_leaves {
        free_leaves(block, &mut children, free);
    }
    all_leaves
}

/// Lets go of the elements of an array, and gives back whether it freed the array itself.
#[inline]
fn release_array(
    object: u64,
    code: u64,
    block: u64,
    stack: &mut Stack,
    free: &impl Fn(*mut u8),
) -> bool {
    let shape = arrays::shape(object);
    if shape & arrays::PART != 0 {
        for child in collect_part(object) {
            stack.let_go(child);
        }
        stack.let_go(memory::read(object, arrays::WHOLE));
    } else if code == 5 {
        let elements = arrays::elements(object);
        let used = arrays::used(object);
        if used <= 8 {
            let mut children = Children::<8>::new();
            let mut all_leaves = true;
            for position in 0..used {
                let child = memory::read(elements.wrapping_add(position.wrapping_mul(8)), 0);
                add_child(&mut children, stack, &mut all_leaves, child);
            }
            if all_leaves {
                free_leaves(block, &mut children, free);
                return true;
            }
        } else {
            for position in 0..used {
                let child = memory::read(elements.wrapping_add(position.wrapping_mul(8)), 0);
                stack.let_go(child);
            }
        }
    }
    if code == 4 && shape & arrays::SECRET != 0 {
        arrays::wipe_secret(object);
    }
    false
}

/// `release` while objects are not checked: the same objects are freed, in the same order, but
/// what is checked or counted for the check is left out, and only the fields that hold objects are
/// visited.
#[inline(never)]
pub(super) fn release_unchecked(object: u64, free: impl Fn(*mut u8)) {
    let mut stack = Stack::new();
    if take_last(object) != 0 {
        stack.push(object);
    }
    while let Some(object) = stack.pop() {
        let header = memory::read(object, HEADER);
        let code = header & 7;
        let block = if code == 7 {
            object.wrapping_sub(8)
        } else {
            object
        };
        let freed = match code {
            1 | 2 => release_fields(object, header, block, &mut stack, &free),
            4 | 5 => release_array(object, code, block, &mut stack, &free),
            6 => {
                native_freed(object);
                false
            }
            7 => {
                let Some(shape) = Shape::from_legacy(memory::read(object, -8)) else {
                    free(memory::pointer(block));
                    continue;
                };
                for child in collect_wide(object, shape) {
                    stack.let_go(child);
                }
                match shape.kind {
                    Kind::Native => native_freed(object),
                    Kind::Numbers => arrays::wipe_secret(object),
                    Kind::Fields | Kind::Closure | Kind::Text | Kind::Objects => {}
                }
                false
            }
            _ => false,
        };
        if !freed {
            free(memory::pointer(block));
        }
    }
}

/// What happens to an object before its memory is freed. `let_go` gets each object that it has a reference to.
#[inline]
pub(super) fn let_go_of_held(object: u64, let_go: impl FnMut(u64)) {
    let header = memory::read(object, HEADER);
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
            let Some(shape) = Shape::from_legacy(memory::read(object, -8)) else {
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
