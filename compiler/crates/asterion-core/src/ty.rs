//! Types in Core.

use std::fmt;

use asterion_span::ItemId;

/// `I.Item`, which is known only where the function is called.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Associated {
    /// The name of the type parameter before the dot.
    pub of: String,
    /// The traits that lead from a need of the type parameter to the trait with this type, because
    /// each of them requires the next. Both ends are included.
    pub path: Box<[ItemId]>,
    /// The name after the dot.
    pub name: String,
}

/// A type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ty {
    /// A type for whole numbers.
    Integer(Integer),
    /// A type for floating-point numbers.
    Float(Float),
    /// A Unicode scalar value (TYP-03).
    Char,
    /// `Bool`
    Bool,
    /// `String`
    String,
    /// `Unit`
    Unit,
    /// `Never`
    Never,
    /// A type parameter of the function, by its name.
    Parameter(String),
    /// A record, sum type, or `opaque` type.
    Named {
        /// Its declaration.
        id: ItemId,
        /// Its name, which a type in another module can share.
        name: String,
        /// What its type parameters stand for.
        arguments: Box<[Ty]>,
    },
    /// Values of the same type, which can be read by their position.
    Array(Box<Ty>),
    /// `I.Item`, which the implementation of a trait for the type before the dot chooses (TYP-34).
    Associated(Associated),
    /// Several values together.
    Tuple(Box<[Ty]>),
    /// A function as a value.
    Function {
        /// The types of its parameters.
        parameters: Box<[Ty]>,
        /// The type of its result.
        result: Box<Ty>,
        /// Its effects, which are a `Row`.
        effects: Box<Ty>,
    },
    /// Effects, and type parameters that stand for others. Each is there once.
    Row(Box<[Ty]>),
    /// An effect, such as `Fail[i32]`. Only in a `Row`, and as the type of its handler.
    Effect {
        /// Its declaration.
        id: ItemId,
        /// Its name.
        name: String,
        /// What its type parameters stand for.
        arguments: Box<[Ty]>,
    },
}

impl Ty {
    /// No effects.
    #[must_use]
    pub fn pure() -> Self {
        Self::Row(Box::default())
    }

    /// Whether this is a `Row` without effects.
    #[must_use]
    pub fn is_pure(&self) -> bool {
        matches!(self, Self::Row(effects) if effects.is_empty())
    }

    /// The types that this one consists of.
    pub fn parts(&self) -> impl Iterator<Item = &Self> {
        let (parts, others) = match self {
            Self::Named { arguments, .. } | Self::Effect { arguments, .. } => {
                (&arguments[..], [None, None])
            }
            Self::Array(element) => (&[][..], [Some(&**element), None]),
            Self::Tuple(parts) | Self::Row(parts) => (&parts[..], [None, None]),
            Self::Function {
                parameters,
                result,
                effects,
            } => (&parameters[..], [Some(&**result), Some(&**effects)]),
            Self::Integer(_)
            | Self::Float(_)
            | Self::Char
            | Self::Bool
            | Self::String
            | Self::Unit
            | Self::Never
            | Self::Associated(_)
            | Self::Parameter(_) => (&[][..], [None, None]),
        };
        parts.iter().chain(others.into_iter().flatten())
    }
}

/// The types for whole numbers (TYP-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Integer {
    /// `i8`
    I8,
    /// `i16`
    I16,
    /// `i32`
    I32,
    /// `i64`
    I64,
    /// `u8`
    U8,
    /// `u16`
    U16,
    /// `u32`
    U32,
    /// `u64`
    U64,
    /// `usize`
    Usize,
}

impl Integer {
    /// All of them.
    pub const ALL: [Self; 9] = [
        Self::I8,
        Self::I16,
        Self::I32,
        Self::I64,
        Self::U8,
        Self::U16,
        Self::U32,
        Self::U64,
        Self::Usize,
    ];

    /// Its name in code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::I16 => "i16",
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::U8 => "u8",
            Self::U16 => "u16",
            Self::U32 => "u32",
            Self::U64 => "u64",
            Self::Usize => "usize",
        }
    }
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(integer) => f.write_str(integer.name()),
            Self::Float(integer) => f.write_str(integer.name()),
            Self::Char => f.write_str("Char"),
            Self::Bool => f.write_str("Bool"),
            Self::String => f.write_str("String"),
            Self::Unit => f.write_str("Unit"),
            Self::Never => f.write_str("Never"),
            Self::Parameter(name) => f.write_str(name),
            Self::Named {
                name, arguments, ..
            }
            | Self::Effect {
                name, arguments, ..
            } => write!(f, "{name}{}", TypeArguments(arguments)),
            Self::Array(element) => write!(f, "Array[{element}]"),
            Self::Associated(ty) => write!(f, "{}.{}", ty.of, ty.name),
            Self::Tuple(parts) => write!(f, "({})", list(parts)),
            Self::Function {
                parameters,
                result,
                effects,
            } => {
                write!(f, "fn({}) -> {result}{}", list(parameters), After(effects))
            }
            Self::Row(effects) => match &effects[..] {
                [only] => write!(f, "{only}"),
                _ => write!(f, "({})", list(effects)),
            },
        }
    }
}

/// ` does Fail[i32]`, or nothing if there are no effects.
pub(crate) struct After<'types>(pub(crate) &'types Ty);

impl fmt::Display for After<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_pure() {
            return Ok(());
        }
        write!(f, " does {}", self.0)
    }
}

/// `[i32, Bool]`, or nothing if there are none.
pub(crate) struct TypeArguments<'types>(pub(crate) &'types [Ty]);

impl fmt::Display for TypeArguments<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return Ok(());
        }
        write!(f, "[{}]", list(self.0))
    }
}

fn list(types: &[Ty]) -> String {
    let types: Vec<_> = types.iter().map(Ty::to_string).collect();
    types.join(", ")
}

/// The types for floating-point numbers (TYP-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Float {
    /// `f32`
    F32,
    /// `f64`
    F64,
}

impl Float {
    /// Its name in code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::F32 => "f32",
            Self::F64 => "f64",
        }
    }
}

/// A type that can be used for calculations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Number {
    /// For whole numbers. A result that does not fit is a panic (TYP-43).
    Integer(Integer),
    /// For floating-point numbers. Every result is rounded as IEEE 754 says (TYP-47).
    Float(Float),
}

impl Number {
    /// All of them.
    pub const ALL: [Self; 11] = [
        Self::Integer(Integer::I8),
        Self::Integer(Integer::I16),
        Self::Integer(Integer::I32),
        Self::Integer(Integer::I64),
        Self::Integer(Integer::U8),
        Self::Integer(Integer::U16),
        Self::Integer(Integer::U32),
        Self::Integer(Integer::U64),
        Self::Integer(Integer::Usize),
        Self::Float(Float::F32),
        Self::Float(Float::F64),
    ];

    /// Its name in code.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Integer(ty) => ty.name(),
            Self::Float(ty) => ty.name(),
        }
    }
}
