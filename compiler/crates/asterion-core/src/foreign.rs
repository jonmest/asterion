//! Functions of foreign code, and what the program checks about their results (FFI-23).

use std::fmt::{self, Display, Formatter};

use asterion_span::ItemId;

use crate::ty::{Float, Integer};

/// A function of foreign code. Calls look like those of any other function. It cannot use handlers,
/// but the functions that it gets use those of the call (FFI-27).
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
    /// What its parameters look like in foreign code. In a function, what foreign code calls it
    /// with is checked at each call.
    pub parameters: Vec<Shape>,
    /// What its result has to be. The program checks that when the function returns (FFI-23).
    pub result: Shape,
    /// The shapes of the types that contain themselves, which [`Shape::Defined`] refers to.
    pub defined: Vec<Shape>,
    /// Whether it returns a promise, which a call waits for (FFI-12).
    pub waits: bool,
}

/// A variant of a type, which is an object with its name in `tag` in foreign code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariantShape {
    /// Its name.
    pub name: String,
    /// Its fields. Those without a name are called `_0`, `_1`, and so on.
    pub fields: Box<[FieldShape]>,
}

/// The variants of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variants {
    /// The name of the type, for messages.
    pub name: String,
    /// Its variants.
    pub variants: Box<[VariantShape]>,
}

/// A function that crosses to foreign code or comes from there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionShape {
    /// Its parameters.
    pub parameters: Box<[Shape]>,
    /// Its result.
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
    /// An array of this length.
    Tuple(Box<[Shape]>),
    /// A record with these fields. Other fields are dropped.
    Record(Box<[FieldShape]>),
    /// `Option`: `null` or `undefined` for `None`, and the value for `Some`.
    Option(Box<Shape>),
    /// A type with variants.
    Variants(Box<Variants>),
    /// A function. What it gets is checked where it comes from foreign code.
    Function(Box<FunctionShape>),
    /// A type that contains itself, by its place in [`Foreign::defined`].
    Defined(usize),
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
            Self::Tuple(parts) => write!(f, "({})", list(parts)),
            Self::Option(inside) => write!(f, "Option[{inside}]"),
            Self::Variants(variants) => f.write_str(&variants.name),
            Self::Function(function) => {
                let FunctionShape { parameters, result } = &**function;
                write!(f, "fn({}) -> {result}", list(parameters))
            }
            Self::Defined(place) => write!(f, "#{place}"),
            Self::Unchecked => f.write_str("?"),
        }
    }
}

fn list(shapes: &[Shape]) -> String {
    let shapes = shapes.iter().map(ToString::to_string);
    shapes.collect::<Vec<_>>().join(", ")
}
