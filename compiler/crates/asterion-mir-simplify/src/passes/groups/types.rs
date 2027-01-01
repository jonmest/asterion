//! The parts and shapes of objects, and the arrays that are taken out of one.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::PlaceStep;
use asterion_mir::ownership;
use asterion_mir::{Class, FunctionId, LocalId, Statement, Value};

/// A part of an object: the field at a position, with the class of its values. Two variants can have values of
/// different classes at one position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Part {
    pub(crate) field: u32,
    pub(crate) class: Class,
}

/// The variant of an object and the classes of its fields.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Shape {
    pub(crate) tag: u16,
    pub(crate) classes: Vec<Class>,
}

impl Shape {
    pub(super) fn class_of(&self, field: u32) -> Option<Class> {
        self.classes.get(usize::try_from(field).ok()?).copied()
    }
}

/// What the objects of a local become.
#[derive(Debug, Clone)]
pub(crate) struct Apart {
    /// Whether somebody asks for the variant.
    pub(crate) has_tag: bool,
    pub(crate) parts: BTreeSet<Part>,
    /// The object that is made where one leaves the function.
    pub(crate) made_again: Option<Shape>,
    /// The function of a closure that is made where one leaves, if the object is a closure.
    pub(crate) made_closure: Option<FunctionId>,
}

/// Takes an array out of its place in an object, right before it changes. The way to it begins in a field of the object.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Emptied {
    pub(crate) object: LocalId,
    pub(crate) field: u32,
    /// The way from the field on, or 0 if the array is in the field itself.
    pub(crate) rest: u64,
    pub(crate) position: LocalId,
}

/// The numbers that locals of a function are, for the ways to places.
#[derive(Debug, Default)]
pub(crate) struct Numbers(BTreeMap<LocalId, u64>);

impl Numbers {
    pub(crate) fn note(&mut self, statement: &Statement) {
        if let Statement::Let(local, Value::Number(number)) = statement {
            self.0.insert(*local, *number);
        }
    }

    /// What a value does if it empties a place whose way is known.
    pub(crate) fn emptied(&self, value: &Value) -> Option<Emptied> {
        let [object, path, position] = ownership::emptied_place(value)?;
        let (step, rest) = PlaceStep::first(*self.0.get(&path)?)?;
        let field = match step {
            PlaceStep::Field(field) => field,
            // The one field of the cell.
            PlaceStep::Cell => 0,
            PlaceStep::Element => return None,
        };
        Some(Emptied {
            object,
            field,
            rest,
            position,
        })
    }
}
