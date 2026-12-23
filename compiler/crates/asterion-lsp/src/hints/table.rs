//! Functions of the standard library that can stop the program, and the hint for each.

use asterion_compile::Library;
use asterion_span::ItemId;
use asterion_spec::library::paths;

const OPTION_EXPECT: &str =
    "stops the program when the value is `None`; `unwrap_or` gives a value instead";
const RESULT_EXPECT: &str =
    "stops the program when the value is `Err`; `?` passes the failure on instead";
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
    Function::new(paths::OPTION, "expect", None, OPTION_EXPECT, None),
    Function::new(paths::RESULT, "expect", None, RESULT_EXPECT, None),
    Function::new(paths::ARRAY, "slice", None, SLICE, Some("checked_slice")),
    Function::new(
        paths::STRING,
        "split",
        Some(1),
        SPLIT,
        Some("checked_split"),
    ),
    Function::new(
        paths::STRING,
        "split_once",
        Some(1),
        SPLIT_ONCE,
        Some("checked_split_once"),
    ),
    Function::new(
        paths::STRING,
        "replace",
        Some(1),
        REPLACE,
        Some("checked_replace"),
    ),
    Function::new(
        paths::RANDOM,
        "between",
        None,
        BETWEEN,
        Some("checked_between"),
    ),
    Function::new(paths::RANDOM, "text", None, TEXT, Some("checked_text")),
    Function::new(paths::I8, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::I16, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::I32, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::I64, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::U8, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::U16, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::U32, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::U64, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::USIZE, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::F32, "clamp", None, CLAMP, Some("checked_clamp")),
    Function::new(paths::F64, "clamp", None, CLAMP, Some("checked_clamp")),
];

/// The function of the standard library named `name`, if it can stop the program.
pub(crate) fn find(library: &Library, item: ItemId, name: &str) -> Option<&'static Function> {
    let module = library.place_of(item.file, name)?;
    FUNCTIONS
        .iter()
        .find(|function| function.module == module && function.name == name)
}

#[cfg(test)]
mod tests {
    use asterion_compile::Library;

    use super::FUNCTIONS;

    // [TYP-65]
    #[test]
    fn each_function_in_the_table_is_in_the_library() {
        let library = Library::new();
        for function in FUNCTIONS {
            let names = [Some(function.name), function.partner];
            for name in names.into_iter().flatten() {
                assert!(
                    library.has(function.module, name),
                    "{}.{name}",
                    function.module
                );
            }
        }
    }
}
