//! The traits that can be derived, and what the compiler writes for each.

use asterion_span::{Symbol, SymbolTable};
use asterion_syntax::ast::{self, AstNode};

use crate::source_map;

/// A trait that can be derived.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Derivable {
    Eq,
    Ord,
    Debug,
    /// Only for `opaque` types, which do not need a function for it. For others, this is a mistake.
    Display,
    /// `Encode` of `std/json`.
    Encode,
    /// `Decode` of `std/json`.
    Decode,
    /// `FromRow` of `std/database`, only for records.
    FromRow,
    /// `FromColumn` of `std/database/types`, only for `opaque` types around another and for sum
    /// types whose variants all hold nothing.
    FromColumn,
    /// `ToPart` of `std/database`, only for sum types whose variants all hold nothing. Those around
    /// another type pass it on.
    ToPart,
    /// `Arguments` of `std/args`.
    Arguments,
    /// `FromCsv` of `std/csv`, only for records.
    FromCsv,
    /// `FromField` of `std/csv`, only for sum types whose variants all hold nothing.
    FromField,
    /// `ToAttribute` of `std/dynamo`, which is written as `Encode` is.
    ToAttribute,
    /// `FromAttribute` of `std/dynamo`, which is written as `Decode` is.
    FromAttribute,
    /// `Arbitrary` of `std/property`.
    Arbitrary,
}

/// A function that the compiler writes for a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DerivedFunction {
    /// The one that `Derivable::function` names.
    Main,
    /// `shape` of `Decode`: what the type is read from (TYP-39).
    Shape,
    /// `is_text` of `Encode`, only for a sum type whose variants all hold nothing (TYP-26).
    IsText,
    /// `debug_parts` of `Debug`: the value as data (TYP-50).
    Parts,
}

impl DerivedFunction {
    pub(crate) fn name(self, of: Derivable) -> &'static str {
        match self {
            Self::Main => of.function(),
            Self::Shape => "shape",
            Self::IsText => "is_text",
            Self::Parts => "debug_parts",
        }
    }
}

/// The module with `Json` and the traits for it.
pub(crate) const JSON: &str = "std/json";

/// The module with the data that `Debug` makes of a value.
pub(crate) const DEBUG: &str = "std/debug";

/// The module with the rows of a database and the trait for them.
pub(crate) const DATABASE: &str = "std/database";

/// The module with the values of a database and the trait for a column.
pub(crate) const DATABASE_TYPES: &str = "std/database/types";

/// The module with the options of a program and the trait for them.
pub(crate) const ARGS: &str = "std/args";

/// The module with the rows of CSV and the trait for them.
pub(crate) const CSV: &str = "std/csv";

/// The module with the attributes of a database and the traits for them.
pub(crate) const DYNAMO: &str = "std/dynamo";

/// The module with the trait for values that are made up for tests.
pub(crate) const PROPERTY: &str = "std/property";

impl Derivable {
    const ALL: &[Self] = &[
        Self::Eq,
        Self::Ord,
        Self::Debug,
        Self::Display,
        Self::Encode,
        Self::Decode,
        Self::FromRow,
        Self::FromColumn,
        Self::ToPart,
        Self::Arguments,
        Self::FromCsv,
        Self::FromField,
        Self::ToAttribute,
        Self::FromAttribute,
        Self::Arbitrary,
    ];

    /// The trait with this name.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|this| this.name() == name)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Eq => "Eq",
            Self::Ord => "Ord",
            Self::Debug => "Debug",
            Self::Display => "Display",
            Self::Encode => "Encode",
            Self::Decode => "Decode",
            Self::FromRow => "FromRow",
            Self::FromColumn => "FromColumn",
            Self::ToPart => "ToPart",
            Self::Arguments => "Arguments",
            Self::FromCsv => "FromCsv",
            Self::FromField => "FromField",
            Self::ToAttribute => "ToAttribute",
            Self::FromAttribute => "FromAttribute",
            Self::Arbitrary => "Arbitrary",
        }
    }

    /// The module of the trait, or `None` for the prelude.
    pub(crate) fn module(self) -> Option<&'static str> {
        match self {
            Self::Eq | Self::Ord | Self::Debug | Self::Display => None,
            Self::Encode | Self::Decode => Some(JSON),
            Self::FromRow | Self::ToPart => Some(DATABASE),
            Self::FromColumn => Some(DATABASE_TYPES),
            Self::Arguments => Some(ARGS),
            Self::FromCsv | Self::FromField => Some(CSV),
            Self::ToAttribute | Self::FromAttribute => Some(DYNAMO),
            Self::Arbitrary => Some(PROPERTY),
        }
    }

    /// The functions that the compiler writes for it, if they fit the type.
    pub(crate) fn functions(self) -> &'static [DerivedFunction] {
        match self {
            Self::Decode => &[DerivedFunction::Main, DerivedFunction::Shape],
            Self::Encode => &[DerivedFunction::Main, DerivedFunction::IsText],
            Self::Debug => &[DerivedFunction::Main, DerivedFunction::Parts],
            Self::Eq
            | Self::Ord
            | Self::Display
            | Self::FromRow
            | Self::FromColumn
            | Self::ToPart
            | Self::Arguments
            | Self::FromCsv
            | Self::FromField
            | Self::ToAttribute
            | Self::FromAttribute
            | Self::Arbitrary => &[DerivedFunction::Main],
        }
    }

    /// The name of the function that the trait is there for.
    pub(crate) fn function(self) -> &'static str {
        match self {
            Self::Eq => "eq",
            Self::Ord => "compare",
            Self::Debug => "debug",
            Self::Display => "display",
            Self::Encode => "encode",
            Self::Decode => "decode",
            Self::FromRow => "from_row",
            Self::FromColumn => "from_column",
            Self::ToPart => "to_part",
            Self::Arguments => "reader",
            Self::FromCsv => "from_csv",
            Self::FromField => "from_field",
            Self::ToAttribute => "to_attribute",
            Self::FromAttribute => "from_attribute",
            Self::Arbitrary => "arbitrary",
        }
    }

    /// Whether what is written uses the names for the outside (TYP-67).
    pub(crate) fn is_for_the_outside(self) -> bool {
        match self {
            Self::Eq | Self::Ord | Self::Debug | Self::Display | Self::Arbitrary => false,
            Self::Encode
            | Self::Decode
            | Self::FromRow
            | Self::FromColumn
            | Self::ToPart
            | Self::Arguments
            | Self::FromCsv
            | Self::FromField
            | Self::ToAttribute
            | Self::FromAttribute => true,
        }
    }

    /// Whether what is written for a variant has its name in `type` (TYP-26).
    pub(super) fn is_tagged(self) -> bool {
        matches!(
            self,
            Self::Encode | Self::Decode | Self::ToAttribute | Self::FromAttribute
        )
    }

    /// The trait that reads what this one writes with the names for the outside, if it writes.
    pub(in crate::derive) fn reading_half(self) -> Option<&'static str> {
        let half = match self {
            Self::Encode => Self::Decode,
            Self::ToAttribute => Self::FromAttribute,
            Self::ToPart => Self::FromColumn,
            Self::Eq
            | Self::Ord
            | Self::Debug
            | Self::Display
            | Self::Decode
            | Self::FromRow
            | Self::FromColumn
            | Self::Arguments
            | Self::FromCsv
            | Self::FromField
            | Self::FromAttribute
            | Self::Arbitrary => return None,
        };
        Some(half.name())
    }

    /// Whether an `opaque` type names a function that checks what is read (MOD-21).
    pub(crate) fn is_checked(self) -> bool {
        matches!(self, Self::Decode | Self::FromAttribute | Self::FromColumn)
    }
}

/// What a name after `deriving` stands for: itself, or both halves of `Codec`.
pub(crate) fn parts(name: &str) -> &'static [Option<Derivable>] {
    if name == CODEC {
        &[Some(Derivable::Encode), Some(Derivable::Decode)]
    } else {
        &[None]
    }
}

/// Whether what a name after `deriving` stands for uses the names for the outside (TYP-67).
pub(crate) fn uses_outside_names(name: &ast::TypeName) -> bool {
    let name = source_map::without_spaces(name.syntax());
    name == CODEC || Derivable::named(&name).is_some_and(Derivable::is_for_the_outside)
}

/// The name after `deriving` that stands for `Encode` and `Decode` together.
pub(super) const CODEC: &str = "Codec";

/// The name after `deriving` that only an effect can have (PRG-20).
pub(super) const REMOTE: &str = "Remote";

/// The names of the parameters of the function.
pub(crate) fn parameters(of: Derivable, symbols: &SymbolTable) -> Vec<Symbol> {
    let names: &[&str] = match of {
        Derivable::Eq | Derivable::Ord => &["self", "other"],
        Derivable::Debug
        | Derivable::Display
        | Derivable::Encode
        | Derivable::ToPart
        | Derivable::ToAttribute => &["self"],
        Derivable::Decode => &["json"],
        Derivable::FromRow | Derivable::FromCsv => &["row"],
        Derivable::FromColumn => &["cell"],
        Derivable::FromField => &["text"],
        Derivable::Arguments | Derivable::Arbitrary => &[],
        Derivable::FromAttribute => &["attribute"],
    };
    names.iter().map(|name| symbols.intern(name)).collect()
}
