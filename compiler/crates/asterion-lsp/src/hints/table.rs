//! Functions of the standard library that can stop the program, and the hint for each.

use asterion_compile::Library;
use asterion_span::ItemId;

const OPTION_EXPECT: &str =
    "stops the program when the value is `None`; `unwrap_or` gives a value instead";
const RESULT_EXPECT: &str =
    "stops the program when the value is `Err`; `or_fail` returns the error instead";
const SLICE: &str =
    "stops the program when the range is not in the array; `checked_slice` gives `None` instead";
const SPLIT: &str =
    "stops the program when the separator is empty; `checked_split` gives `None` instead";
const SPLIT_ONCE: &str =
    "stops the program when the separator is empty; `checked_split_once` gives `None` instead";
const REPLACE: &str =
    "stops the program when the part is empty; `checked_replace` gives `None` instead";
const CLAMP: &str =
    "stops the program when low is above high; `checked_clamp` gives `None` instead";
const BETWEEN: &str =
    "stops the program when low is above high; `checked_between` gives `None` instead";
const TEXT: &str =
    "stops the program when there are no characters; `checked_text` gives `None` instead";

/// A function of the standard library that can stop the program, and its hint.
pub(crate) struct Function {
    /// Its module, such as `std/string`.
    pub(crate) module: &'static str,
    /// Its name.
    pub(crate) name: &'static str,
    /// The parameter that must be a non-empty text written in the code, if any.
    pub(crate) text: Option<usize>,
    /// What the hint says.
    pub(crate) message: &'static str,
    /// The name of the safe partner, if it takes the same arguments.
    pub(crate) partner: Option<&'static str>,
}

impl Function {
    const fn new(
        module: &'static str,
        name: &'static str,
        text: Option<usize>,
        message: &'static str,
        partner: Option<&'static str>,
    ) -> Self {
        Self {
            module,
            name,
            text,
            message,
            partner,
        }
    }
}

/// The functions of the standard library that can stop the program.
pub(crate) const FUNCTIONS: &[Function] = &[
    Function::new("std/option", "expect", None, OPTION_EXPECT, None),
    Function::new("std/result", "expect", None, RESULT_EXPECT, None),
    Function::new("std/array", "slice", None, SLICE, Some("checked_slice")),
    Function::new("std/string", "split", Some(1), SPLIT, Some("checked_split")),
    Function::new(
        "std/string",
        "split_once",
        Some(1),
        SPLIT_ONCE,
        Some("checked_split_once"),
    ),
    Function::new(
        "std/string",
        "replace",
        Some(1),
        REPLACE,
        Some("checked_replace"),
    ),
    Function::new(
        "std/random",
        "between",
        None,
        BETWEEN,
        Some("checked_between"),
    ),
    Function::new("std/random", "text", None, TEXT, Some("checked_text")),
    Function::new("std/i8", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/i16", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/i32", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/i64", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/u8", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/u16", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/u32", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/u64", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/usize", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/f32", "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new("std/f64", "clamp", None, CLAMP, Some("checked_clamp")),
];

/// The function of the standard library named `name`, if it can stop the program.
pub(crate) fn find(library: &Library, item: ItemId, name: &str) -> Option<&'static Function> {
    let module = library.place_of(item.file, name)?;
    FUNCTIONS
        .iter()
        .find(|function| function.module == module && function.name == name)
}
