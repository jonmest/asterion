//! What somebody else sees of an object while a function of the runtime library changes it (EXP-07).
//!
//! Values never change. A function that writes into an array which somebody else has gives no crash and no wrong
//! count, only wrong values. So everything that others have is written down as text before a call and after it.

use std::collections::BTreeSet;
use std::fmt::Write;

use asterion_abi::{Kind, MASK, MASKED, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::{arrays, text, values};

use crate::exports;

use crate::contracts::arguments::Tree;

/// Everything that an object says, also through what is in it.
fn looks(object: u64) -> String {
    let mut said = String::new();
    write_looks(object, &mut said);
    said
}

fn write_looks(object: u64, said: &mut String) {
    let Some(shape) = Shape::from_word(memory::read(object, SHAPE)) else {
        write!(said, "no object").unwrap();
        return;
    };
    match shape.kind {
        Kind::Text => write!(said, "{:?}", text::string(object)).unwrap(),
        Kind::Numbers => write!(said, "{:?}", words(object)).unwrap(),
        Kind::Objects => {
            said.push('[');
            for element in words(object) {
                write_looks(element, said);
                said.push(' ');
            }
            said.push(']');
        }
        Kind::Fields => {
            write!(said, "{}(", shape.tag).unwrap();
            for field in 0..shape.fields {
                let word = objects::field(object, field);
                if is_object(object, shape, field) {
                    write_looks(word, said);
                } else {
                    write!(said, "{word}").unwrap();
                }
                said.push(' ');
            }
            said.push(')');
        }
        Kind::Closure | Kind::Native => write!(said, "{object}").unwrap(),
    }
}

/// The words of the elements of an array.
fn words(array: u64) -> Vec<u64> {
    let positions = 0..arrays::length(array);
    positions
        .map(|position| arrays::element(array, position))
        .collect()
}

fn is_object(object: u64, shape: Shape, field: u32) -> bool {
    let mask = asterion_abi::mask_offset(shape.fields, field).unwrap_or(MASK);
    memory::read(object, mask) & (1 << (field % MASKED)) != 0
}

/// The objects in the fields or elements of an object.
fn inside(object: u64) -> Vec<u64> {
    let Some(shape) = Shape::from_word(memory::read(object, SHAPE)) else {
        return Vec::new();
    };
    match shape.kind {
        Kind::Objects => words(object),
        Kind::Fields => (0..shape.fields)
            .filter(|field| is_object(object, shape, *field))
            .map(|field| objects::field(object, field))
            .collect(),
        Kind::Text | Kind::Numbers | Kind::Closure | Kind::Native => Vec::new(),
    }
}

/// Everything in an object but the object itself, once each.
pub(super) fn all_inside(object: u64) -> BTreeSet<u64> {
    let mut found = BTreeSet::new();
    let mut left = inside(object);
    while let Some(next) = left.pop() {
        if found.insert(next) {
            left.extend(inside(next));
        }
    }
    found
}

/// An object that somebody else has, and what it said before the call.
pub(super) struct Seen {
    object: u64,
    before: String,
}

impl Seen {
    /// A `Map` notes the order of its keys in itself when somebody asks for it, which nobody can see. So it is
    /// asked for before.
    pub(super) fn of(object: u64, name: &str, tree: Tree) -> Seen {
        if name == "map" && tree == Tree::Hashed {
            objects::release(exports::ast_map_walk(object).value);
        }
        Seen {
            object,
            before: looks(object),
        }
    }

    /// Lets go of the reference that somebody else had.
    pub(super) fn release(self) {
        objects::release(self.object);
    }

    pub(super) fn assert_same(&self, said: &str) {
        assert_eq!(looks(self.object), self.before, "{said}");
    }
}

// [EXP-07]
#[test]
fn a_change_deep_inside_is_seen() {
    let numbers = arrays::new(&[1, 2], Kind::Numbers);
    let outer = values::object_array(&[values::fields(0, &[7, numbers], 0b10)]);
    let seen = Seen::of(outer, "array", Tree::Hashed);
    assert_eq!(seen.before, "[0(7 [1, 2] ) ]");
    assert_eq!(all_inside(outer).len(), 2);
    let changed = arrays::with_owned(numbers, 1, 5);
    assert_eq!(changed, numbers);
    assert_ne!(looks(outer), seen.before);
    objects::release(outer);
}
