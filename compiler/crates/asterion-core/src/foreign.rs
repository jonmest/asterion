//! Functions of foreign code, and what the program checks about their results (FFI-23).

use std::fmt::{self, Display, Formatter};

use asterion_span::ItemId;

use crate::ty::{Float, Integer};

/// A function of foreign code. Calls look like those of any other function, but it cannot use
/// handlers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreign {
    /// What calls refer to.
    pub id: ItemId,
    /// Its name, also in the foreign code.
    pub name: String,
    /// The place of its package in the list of all packages. The program itself is the first one.
    pub package: usize,
    /// The file that contains it, from the folder that the paths of modules of its package start
    /// from.
    pub file: String,
    /// Its parameters. For one that is a function: what the values have to be that foreign code
    /// calls it with, which the program checks at each call. `None` for the others.
    pub parameters: Vec<Option<Vec<Shape>>>,
    /// What its result has to be. The program checks that when the function returns (FFI-23).
    pub result: Shape,
}

/// A field of a record from foreign code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldShape {
    /// Its name.
    pub name: String,
    /// What its value has to look like.
    pub shape: Shape,
}

/// What a value from foreign code has to look like.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// Whatever the foreign code returns is ignored.
    Unit,
    /// `Bool`
    Bool,
    /// A whole number in the range of the type.
    Integer(Integer),
    /// A floating-point number that the type can hold.
    Float(Float),
    /// One Unicode scalar value.
    Char,
    /// Text without broken pairs of surrogates.
    String,
    /// An array, whose elements all have this shape.
    Array(Box<Shape>),
    /// A record with these fields. Other fields are dropped.
    Record(Box<[FieldShape]>),
    /// Any value. Its type is a type parameter, so the foreign code only passes it on.
    Unchecked,
}

impl Display for Shape {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unit => f.write_str("Unit"),
            Self::Bool => f.write_str("Bool"),
            Self::Integer(ty) => f.write_str(ty.name()),
            Self::Float(ty) => f.write_str(ty.name()),
            Self::Char => f.write_str("Char"),
            Self::String => f.write_str("String"),
            Self::Array(element) => write!(f, "Array[{element}]"),
            Self::Record(fields) => {
                let fields = fields.iter();
                let fields = fields.map(|FieldShape { name, shape }| format!("{name}: {shape}"));
                let fields = fields.collect::<Vec<_>>();
                if fields.is_empty() {
                    return f.write_str("{}");
                }
                write!(f, "{{ {} }}", fields.join(", "))
            }
            Self::Unchecked => f.write_str("?"),
        }
    }
}
