//! The objects that are left to visit while a reference is let go of or a value is shared.

use asterion_abi::{HANDLERS, Kind, LENGTH, SHAPE, Shape};

use crate::{memory, objects};

/// How many objects `Left` keeps on the stack before it needs memory of its own.
const NEAR: usize = 16;

/// The objects that are left to visit, the last one first. The first `NEAR` are on the stack, so
/// that letting go of or sharing an ordinary object needs no memory.
pub(crate) struct Left {
    near: [u64; NEAR],
    /// How many of `near` are used.
    used: usize,
    /// The objects that came while `near` was full, after those in it.
    far: Vec<u64>,
}

impl Left {
    pub(crate) const fn new() -> Left {
        Left {
            near: [0; NEAR],
            used: 0,
            far: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, object: u64) {
        if self.far.is_empty()
            && let Some(slot) = self.near.get_mut(self.used)
        {
            *slot = object;
            self.used += 1;
            return;
        }
        self.far.push(object);
    }

    pub(crate) fn pop(&mut self) -> Option<u64> {
        if let Some(object) = self.far.pop() {
            return Some(object);
        }
        self.used = self.used.checked_sub(1)?;
        self.near.get(self.used).copied()
    }

    /// Adds the objects that `object` holds to them.
    pub(crate) fn push_objects(&mut self, object: u64) {
        let Some(shape) = Shape::from_word(memory::read(object, SHAPE)) else {
            return;
        };
        match shape.kind {
            Kind::Fields | Kind::Closure => {
                self.push_fields(object, shape.fields, 0);
            }
            Kind::Objects => {
                let length = memory::read(object, LENGTH);
                for element in 0..u32::try_from(length).unwrap_or(0) {
                    self.push(memory::read(object, objects::field_offset(element)));
                }
            }
            Kind::Text | Kind::Numbers | Kind::Native => {}
        }
    }

    /// Adds the objects in the fields of `object` from `first` on, of which it has `fields`.
    pub(crate) fn push_fields(&mut self, object: u64, fields: u32, first: u32) {
        for field in first..fields {
            if objects::is_marked(object, fields, field) {
                self.push(memory::read(object, objects::field_offset(field)));
            }
        }
    }

    /// Adds the handlers that an object of handlers does not count (`HANDLERS`).
    pub(crate) fn push_handlers(&mut self, object: u64) {
        let Some(shape) = Shape::from_word(memory::read(object, SHAPE)) else {
            return;
        };
        if shape.kind != Kind::Fields || shape.tag != HANDLERS {
            return;
        }
        for field in 0..shape.fields {
            let handlers = memory::read(object, objects::field_offset(field));
            if handlers != 0 && !objects::is_marked(object, shape.fields, field) {
                self.push(handlers);
            }
        }
    }
}
