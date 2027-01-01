//! The objects that one holds, and those that are left to visit while a value is shared.

use asterion_abi::{COUNT, HANDLERS, Kind, MASK, MASKED, SHAPE, STATIC, Shape};

use crate::{checks, memory, objects};

/// How many objects `Left` keeps on the stack before it needs memory of its own.
const NEAR: usize = 16;

/// The objects that are left to visit, the last one first. The first `NEAR` are on the stack, so
/// that sharing an ordinary value needs no memory.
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
}

/// The objects that nobody has any more and that are not freed yet, the last one first. Each has the
/// address of the next one where its count was. So letting go of a value takes no memory, however long the
/// chain of its objects is.
pub(crate) struct Gone(u64);

impl Gone {
    pub(crate) const fn new() -> Self {
        Self(0)
    }

    /// Lets go of a reference to an object, which comes to the others if that was the last one.
    #[inline]
    pub(crate) fn let_go(&mut self, object: u64) {
        if object != 0 && objects::is_last(object) {
            memory::write(object, COUNT, self.0);
            self.0 = object;
        }
    }

    #[inline]
    pub(crate) fn next(&mut self) -> Option<u64> {
        let object = self.0;
        if object == 0 {
            return None;
        }
        self.0 = memory::read(object, COUNT);
        Some(object)
    }
}

/// Whether an object has only its memory to let go of: a text, or one whose fields are numbers. It says no
/// for some that are rare.
#[inline]
pub(crate) fn holds_nothing(object: u64) -> bool {
    let shape = memory::read(object, SHAPE);
    match Kind::from_code(shape & 0xff) {
        Some(Kind::Fields | Kind::Closure) => {
            memory::read(object, MASK) == 0 && shape >> 32 <= u64::from(MASKED)
        }
        Some(Kind::Text) => true,
        Some(Kind::Numbers | Kind::Objects | Kind::Native) | None => false,
    }
}

/// Gives `visit` each object that `object` holds, whose second word is `shape`: from its first field or
/// element to its last. Whoever frees an array asks `parts::part_is_gone` before this.
#[inline]
pub(crate) fn visit_objects(object: u64, shape: u64, mut visit: impl FnMut(u64)) {
    match Kind::from_code(shape & 0xff) {
        Some(Kind::Fields | Kind::Closure) => {
            let fields = u32::try_from(shape >> 32).unwrap_or(u32::MAX);
            let mut mask = memory::read(object, MASK) & first_mask(fields);
            while mask != 0 {
                let inner = objects::field(object, mask.trailing_zeros());
                if inner != 0 {
                    visit(inner);
                }
                mask &= mask - 1;
            }
            for field in MASKED..fields {
                if objects::is_marked(object, fields, field) {
                    let inner = objects::field(object, field);
                    if inner != 0 {
                        visit(inner);
                    }
                }
            }
        }
        // Also an array of numbers can hold an object: a part of another one holds that one.
        Some(Kind::Objects | Kind::Numbers) => objects::each_held(object, visit),
        Some(Kind::Text | Kind::Native) | None => {}
    }
}

/// The bits of the first mask of an object with `fields` fields that stand for one of them.
#[inline]
fn first_mask(fields: u32) -> u64 {
    u64::MAX
        .checked_shr(MASKED.saturating_sub(fields))
        .unwrap_or(0)
}

/// Gives `visit` the handlers that an object of handlers does not count (`HANDLERS`).
#[inline]
pub(crate) fn visit_handlers(object: u64, shape: u64, mut visit: impl FnMut(u64)) {
    if shape & 0xff != Kind::Fields.code() || Shape::tag_of(shape) != u64::from(HANDLERS) {
        return;
    }
    let fields = u32::try_from(shape >> 32).unwrap_or(u32::MAX);
    for field in 0..fields {
        let handlers = objects::field(object, field);
        if handlers != 0 && !objects::is_marked(object, fields, field) {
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
        let shape = memory::read(object, SHAPE);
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
        memory::write(object, COUNT, (-count).cast_unsigned());
    }
    count > 0
}

/// Makes an object and everything that it holds static.
pub fn make_static(object: u64) {
    let mut left = Left::new();
    left.push(object);
    while let Some(object) = left.pop() {
        if objects::count(object) == STATIC {
            continue;
        }
        objects::check(object);
        memory::write(object, COUNT, STATIC.cast_unsigned());
        checks::count_alive(-1);
        visit_objects(object, memory::read(object, SHAPE), |inner| {
            left.push(inner);
        });
    }
}
