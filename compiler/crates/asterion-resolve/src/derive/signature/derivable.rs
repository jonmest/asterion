//! The traits that can be derived, and what the compiler writes for each.

use asterion_span::{Symbol, SymbolTable};
use asterion_spec::library::names;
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
    /// `Encode` of `std/encoding`.
    Encode,
    /// `Decode` of `std/encoding`.
    Decode,
    /// `Shaped` of `std/encoding`, which `Encode` and `Decode` need. The compiler writes it with the
    /// first of them, and nobody names it after `deriving`.
    Shaped,
    /// `FromRow` of `std/database`, for records, whose fields are the columns, and for types that
    /// one column holds.
    FromRow,
    /// `FromColumn` of `std/database`, only for `opaque` types around another and for sum types
    /// whose variants all hold nothing.
    FromColumn,
    /// `ToRow` of `std/database`, only for records.
    ToRow,
    /// `ToSql` of `std/database`, only for sum types whose variants all hold nothing. Those around
    /// another type pass it on.
    ToSql,
    /// `Arguments` of `std/system/args`.
    Arguments,
    /// `ToAttribute` of `std/dynamo`, which is written as `Encode` is.
    ToAttribute,
    /// `FromAttribute` of `std/dynamo`, which is written as `Decode` is.
    FromAttribute,
    /// `Arbitrary` of `std/testing`.
    Arbitrary,
}

/// A function that the compiler writes for a trait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DerivedFunction {
    /// The one that `Derivable::function` names.
    Main,
    /// `shape` of `Shaped`: what the type looks like outside of the program (TYP-39).
    Shape,
    /// `debug_parts` of `Debug`: the value as data (TYP-50).
    Parts,
}

impl DerivedFunction {
    pub(crate) fn name(self, of: Derivable) -> &'static str {
        match self {
            Self::Main | Self::Shape => of.function(),
            Self::Parts => "debug_parts",
        }
    }
}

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
        Self::ToRow,
        Self::ToSql,
        Self::Arguments,
        Self::ToAttribute,
        Self::FromAttribute,
        Self::Arbitrary,
    ];

    /// The trait with this name.
    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|this| this.name() == name)
    }

    /// Whether it is about the rows, columns, and values of a database.
    pub(crate) const fn is_in_a_table(self) -> bool {
        matches!(
            self,
            Self::FromRow | Self::FromColumn | Self::ToRow | Self::ToSql
        )
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Eq => "Eq",
            Self::Ord => "Ord",
            Self::Debug => "Debug",
            Self::Display => "Display",
            Self::Encode => "Encode",
            Self::Decode => "Decode",
            Self::Shaped => "Shaped",
            Self::FromRow => "FromRow",
            Self::FromColumn => "FromColumn",
            Self::ToRow => "ToRow",
            Self::ToSql => "ToSql",
            Self::Arguments => "Arguments",
            Self::ToAttribute => "ToAttribute",
            Self::FromAttribute => "FromAttribute",
            Self::Arbitrary => "Arbitrary",
        }
    }

    /// The module of the trait, or `None` for the prelude.
    pub(crate) fn module(self) -> Option<&'static str> {
        match self {
            Self::Eq | Self::Ord | Self::Debug | Self::Display => None,
            Self::Encode => Some(names::ENCODE.module),
            Self::Decode => Some(names::DECODE.module),
            Self::Shaped => Some(names::SHAPED.module),
            Self::FromRow => Some(names::FROM_ROW.module),
            Self::ToRow => Some(names::TO_ROW.module),
            Self::ToSql => Some(names::TO_SQL.module),
            Self::FromColumn => Some(names::FROM_COLUMN.module),
            Self::Arguments => Some(names::ARGUMENTS.module),
            Self::ToAttribute => Some(names::TO_ATTRIBUTE.module),
            Self::FromAttribute => Some(names::FROM_ATTRIBUTE.module),
            Self::Arbitrary => Some(names::ARBITRARY.module),
        }
    }

    /// The functions that the compiler writes for it, if they fit the type.
    pub(crate) fn functions(self) -> &'static [DerivedFunction] {
        match self {
            Self::Debug => &[DerivedFunction::Main, DerivedFunction::Parts],
            Self::Shaped => &[DerivedFunction::Shape],
            Self::Eq
            | Self::Ord
            | Self::Display
            | Self::Encode
            | Self::Decode
            | Self::FromRow
            | Self::FromColumn
            | Self::ToRow
            | Self::ToSql
            | Self::Arguments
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
            Self::Shaped => "shape",
            Self::FromRow => "from_row",
            Self::FromColumn => "from_column",
            Self::ToRow => "to_row",
            Self::ToSql => "to_sql",
            Self::Arguments => "reader",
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
            | Self::Shaped
            | Self::FromRow
            | Self::FromColumn
            | Self::ToRow
            | Self::ToSql
            | Self::Arguments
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
            Self::ToSql => Self::FromColumn,
            Self::ToRow => Self::FromRow,
            Self::Eq
            | Self::Ord
            | Self::Debug
            | Self::Display
            | Self::Decode
            | Self::Shaped
            | Self::FromRow
            | Self::FromColumn
            | Self::Arguments
            | Self::FromAttribute
            | Self::Arbitrary => return None,
        };
        Some(half.name())
    }

    /// Whether it needs `Shaped`.
    pub(crate) fn is_shaped(self) -> bool {
        matches!(self, Self::Encode | Self::Decode)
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
        | Derivable::ToRow
        | Derivable::ToSql
        | Derivable::ToAttribute => &["self"],
        Derivable::Decode => &["value"],
        Derivable::FromRow => &["row"],
        Derivable::FromColumn => &["cell"],
        Derivable::Arguments | Derivable::Arbitrary | Derivable::Shaped => &[],
        Derivable::FromAttribute => &["attribute"],
    };
    names.iter().map(|name| symbols.intern(name)).collect()
}
