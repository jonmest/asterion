//! What the code that `deriving` writes names in the standard library.

use crate::library::{Known, paths};

/// What the code that `deriving` writes names in each module.
pub const WRITTEN: &[Written] = &[
    Written {
        module: paths::ARGS_READER,
        names: &[
            "Reader",
            "choice",
            "described",
            "part",
            "record",
            "take",
            "unknown",
            "variant",
        ],
    },
    Written {
        module: paths::COMPARE,
        names: &["_hash_both"],
    },
    Written {
        module: paths::DATABASE,
        names: &["DatabaseError"],
    },
    Written {
        module: paths::DATABASE_CELL,
        names: &["ColumnCell"],
    },
    Written {
        module: paths::DATABASE_COLUMN,
        names: &["checked", "unknown_variant"],
    },
    Written {
        module: paths::DATABASE_QUERY,
        names: &["SqlPart", "WrittenRow", "part_of"],
    },
    Written {
        module: paths::DATABASE_ROW,
        names: &["Row", "column", "only"],
    },
    Written {
        module: paths::DEBUG,
        names: &["DebugParts"],
    },
    Written {
        module: paths::ENCODING,
        names: &[
            "DecodeError",
            "Shape",
            "Value",
            "ValueReader",
            "ValueWriter",
        ],
    },
    Written {
        module: paths::ENCODING_DERIVED,
        names: &[
            "checked",
            "decode_choice",
            "decode_field",
            "decode_variant",
            "mistakes_with",
            "no_mistakes",
            "read_one",
            "shape_of",
            "try_field",
            "unknown_fields",
            "unknown_variant",
            "with_nothing_else",
            "without",
        ],
    },
    Written {
        module: paths::TESTING_ARBITRARY,
        names: &["Choices", "made", "variant"],
    },
];

/// The names in a module that the code of `deriving` uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// The module.
    pub module: &'static str,
    /// The names.
    pub names: &'static [&'static str],
}

/// The declaration `name` of `module` for code that `deriving` writes. `None` if the table does not
/// have it.
#[must_use]
pub fn written(module: &str, name: &str) -> Option<Known> {
    let mut modules = WRITTEN.iter();
    let written = modules.find(|written| written.module == module)?;
    let name = written.names.iter().find(|known| **known == name)?;
    Some(Known {
        module: written.module,
        name,
    })
}
