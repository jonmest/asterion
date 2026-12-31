//! Keys of a program whose hashes somebody made for a purpose.

use std::cmp::Ordering;
use std::ptr;

use asterion_abi::{COUNT, FIELDS, Kind, MASK, Order, SHAPE, Shape};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};

use crate::maps::hashed::nodes::WAYS;
use crate::maps::hashes;
use crate::values;

const COMPARE: extern "C" fn(u64, u64, u64, u64, u64) -> Pair = compare;

pub(super) type Hashes = extern "C" fn(u64, u64, u64, u64) -> Pair;

/// A type of a program whose values are numbers, with a hash of its own.
pub(super) struct Keys {
    pub(super) evidence: u64,
}

/// `compare` of the type, which gives an `Ordering`.
extern "C" fn compare(_: u64, _: u64, _: u64, left: u64, right: u64) -> Pair {
    let tag = match left.cmp(&right) {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    };
    Pair {
        value: values::fields(tag, &[], 0),
        status: 0,
    }
}

fn ended(value: u64) -> Pair {
    Pair { value, status: 0 }
}

pub(super) extern "C" fn good(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended(hashes::word(key))
}

/// As a type has it whose order is written by hand.
pub(super) extern "C" fn none(_: u64, _: u64, _: u64, _: u64) -> Pair {
    ended(0)
}

/// All keys in one place.
pub(super) extern "C" fn same(_: u64, _: u64, _: u64, _: u64) -> Pair {
    ended(77)
}

/// All on one way through the branches, with other bytes in the leaves.
pub(super) extern "C" fn one_way(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended(key << (WAYS * 4) | 5)
}

/// Few places, on ways that part late.
pub(super) extern "C" fn deep(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended((key % 40) << 18 | 3)
}

/// Every third key has none.
pub(super) extern "C" fn some(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended(if key.is_multiple_of(3) {
        0
    } else {
        hashes::word(key)
    })
}

fn closure(code: u64) -> u64 {
    let closure = objects::allocate(32);
    memory::write(closure, COUNT, 1);
    let shape = Shape {
        kind: Kind::Closure,
        tag: Order::Called.tag(),
        fields: 1,
    };
    memory::write(closure, SHAPE, shape.word());
    memory::write(closure, MASK, 0);
    memory::write(closure, FIELDS, code);
    closure
}

/// The address of a function, which is the word at a pointer to it.
fn address(function: *const u64) -> u64 {
    // SAFETY: the caller points to a pointer to a function, which is one word.
    unsafe { function.read() }
}

impl Keys {
    pub(super) fn with(hash: Hashes) -> Self {
        let compare = closure(address(ptr::from_ref(&COMPARE).cast()));
        let hash = closure(address(ptr::from_ref(&hash).cast()));
        Self {
            evidence: values::fields(0, &[compare, hash], 0b11),
        }
    }
}
