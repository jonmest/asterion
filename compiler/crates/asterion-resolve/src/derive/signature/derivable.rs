//! The traits that can be derived, and what the compiler writes for each.

use asterion_span::{Symbol, SymbolTable};
use asterion_spec::library::names;
use asterion_syntax::ast;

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
    /// `_hash` of `Ord`: the hash by which a map finds the value (TYP-91). No program can write or call it.
    Hash,
    /// `read` of `Decode`: reads a value from a reader without a `Value` in between.
    Read,
    /// `write` of `Encode`: writes a value to a writer without a `Value` in between.
    Write,
}

impl DerivedFunction {
    pub(crate) fn name(self, of: Derivable) -> &'static str {
        match self {
            Self::Main | Self::Shape => of.function(),
            Self::Parts => "debug_parts",
            Self::Hash => "_hash",
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

impl Derivable {
    pub(super) const ALL: &[Self] = &[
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
            Self::Arbitrary => Some(names::ARBITRARY.module),
        }
    }

    /// The functions that the compiler writes for it, if they fit the type.
    pub(crate) fn functions(self) -> &'static [DerivedFunction] {
        match self {
            Self::Debug => &[DerivedFunction::Main, DerivedFunction::Parts],
            Self::Shaped => &[DerivedFunction::Shape],
            Self::Ord => &[DerivedFunction::Main, DerivedFunction::Hash],
            Self::Decode => &[DerivedFunction::Main, DerivedFunction::Read],
            Self::Encode => &[DerivedFunction::Main, DerivedFunction::Write],
            Self::Eq
            | Self::Display
            | Self::FromRow
            | Self::FromColumn
            | Self::ToRow
            | Self::ToSql
            | Self::Arguments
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
            | Self::Arguments => true,
        }
    }

    /// Whether what is written for this type has the names in it for the outside. `FromRow` of a type
    /// that one column holds leaves them to `FromColumn` (PRG-217).
    pub(crate) fn uses_names_of(self, item: &ast::TypeDecl) -> bool {
        let has_fields = item.fields().is_some();
        let has_names = has_fields || self != Self::FromRow && item.variants().next().is_some();
        self.is_for_the_outside() && has_names
    }

    /// Whether what is written for a variant can have its name in a field (TYP-102).
    pub(crate) fn is_tagged(self) -> bool {
        matches!(self, Self::Encode | Self::Decode)
    }

    /// The trait that reads what this one writes with the names for the outside, if it writes.
    pub(crate) fn reading_half(self) -> Option<&'static str> {
        let half = match self {
            Self::Encode => Self::Decode,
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
        matches!(self, Self::Decode | Self::FromColumn)
    }
}

/// The names of the parameters of the function.
pub(crate) fn parameters(of: Derivable, symbols: &SymbolTable) -> Vec<Symbol> {
    let names: &[&str] = match of {
        Derivable::Eq | Derivable::Ord => &["self", "other"],
        Derivable::Debug
        | Derivable::Display
        | Derivable::Encode
        | Derivable::ToRow
        | Derivable::ToSql => &["self"],
        Derivable::Decode => &["value"],
        Derivable::FromRow => &["row"],
        Derivable::FromColumn => &["cell"],
        Derivable::Arguments | Derivable::Arbitrary | Derivable::Shaped => &[],
    };
    names.iter().map(|name| symbols.intern(name)).collect()
}
