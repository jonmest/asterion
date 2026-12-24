//! What the code that `deriving` writes names in the standard library.

use crate::library::{Known, names, paths};

/// What a name after `deriving` needs from the library, also without an import.
pub const DERIVED: &[Known] = &[
    names::ARBITRARY,
    names::ARGUMENTS,
    names::DECODE,
    names::ENCODE,
    names::FROM_ATTRIBUTE,
    names::FROM_COLUMN,
    names::FROM_ROW,
    names::TO_ATTRIBUTE,
    names::TO_ROW,
    names::TO_SQL,
    // The names that stand for several declarations.
    derived("Codec", paths::ENCODING),
    derived("Codec", paths::ENCODING_DERIVED),
    derived("Decode", paths::ENCODING_DERIVED),
    derived("Encode", paths::ENCODING_DERIVED),
    derived("Remote", paths::ASYNC),
    derived("Remote", paths::HTTP),
    derived("Remote", paths::REMOTE),
];

const fn derived(name: &'static str, module: &'static str) -> Known {
    Known { module, name }
}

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
        module: paths::ASYNC,
        names: &["Async"],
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
        names: &["SqlPart", "WrittenRow", "embed"],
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
        module: paths::DYNAMO,
        names: &[
            "Attribute",
            "as_object",
            "checked",
            "decode_choice",
            "decode_field",
            "decode_value",
            "decode_variant",
            "object",
            "unknown_variant",
        ],
    },
    Written {
        module: paths::ENCODING,
        names: &["DecodeError", "Shape", "Value"],
    },
    Written {
        module: paths::ENCODING_DERIVED,
        names: &[
            "as_object",
            "decode_choice",
            "decode_field",
            "decode_value",
            "decode_variant",
            "mistakes_with",
            "no_mistakes",
            "shape_of",
            "try_field",
            "try_value",
            "unknown_variant",
            "without",
        ],
    },
    Written {
        module: paths::ENCODING_READING,
        names: &["checked"],
    },
    Written {
        module: paths::HTTP,
        names: &["Http", "HttpError", "HttpStream", "Request", "Response"],
    },
    Written {
        module: paths::TESTING_ARBITRARY,
        names: &["Choices", "made", "variant"],
    },
    Written {
        module: paths::REMOTE,
        names: &[
            "Api",
            "CallProblem",
            "Caller",
            "Feed",
            "Problem",
            "answered",
            "route",
        ],
    },
    Written {
        module: paths::REMOTE_CALLING,
        names: &[
            "Answer",
            "Call",
            "Event",
            "Heard",
            "exchange",
            "feed",
            "listen",
            "outcome",
            "reply",
            "reply_failing",
            "reply_feed",
            "send_within",
            "value",
            "waiting_time",
        ],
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

/// The modules of the library that the code of `deriving (Remote)` names, with the names that stand
/// for them there.
pub const NAMED_BY_REMOTE: &[Known] = &[
    derived("remote", paths::REMOTE),
    derived("calling", paths::REMOTE_CALLING),
    derived("http", paths::HTTP),
    derived("async", paths::ASYNC),
];
