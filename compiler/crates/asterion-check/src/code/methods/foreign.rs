//! Names that functions have in other languages, and what to write instead.

/// Functions of arrays and lists.
const ITEMS: &[(&[&str], &str)] = &[
    (
        &["append", "add", "push_back"],
        "an element is added with `items = items.push(item)`",
    ),
    (
        &["for_each", "foreach", "forEach", "each"],
        "to do something with each element, write `for item in items { ... }`",
    ),
    (
        &["reduce", "foldl", "inject"],
        "elements are combined with `items.fold(start, fn(sum, item) ...)`",
    ),
    (
        &["index_of", "indexOf", "find_index", "findIndex"],
        "the position of an element is `items.position(fn(item) ...)`",
    ),
    (&["includes", "has"], "write `items.contains(item)`"),
    (&["some", "exists"], "write `items.any(fn(item) ...)`"),
    (&["every"], "write `items.all(fn(item) ...)`"),
];

/// Functions of text.
const TEXT: &[(&[&str], &str)] = &[
    (
        &["slice", "substring", "substr"],
        "a part of a text is `text.skip(from).take(count)`, counted in characters",
    ),
    (
        &["index_of", "indexOf", "find"],
        "`text.contains(part)` says whether a part is there, and `text.split_once(part)` gives \
         what is before and after it",
    ),
    (
        &["to_i32", "to_i64", "to_int", "parse_int", "parse"],
        "a number is read with `i32.parse(text)`, which fails if the text is none",
    ),
    (
        &["to_f64", "to_float"],
        "a number is read with `f64.parse(text)`, which fails if the text is none",
    ),
    (
        &["concat", "push", "append", "push_str"],
        "texts are joined as in `\"${first}${second}\"`",
    ),
    (&["includes", "has"], "write `text.contains(part)`"),
    (
        &["to_uppercase", "toUpperCase", "upper"],
        "write `text.to_upper()`",
    ),
    (
        &["to_lowercase", "toLowerCase", "lower"],
        "write `text.to_lower()`",
    ),
    (&["strip"], "write `text.trim()`"),
];

/// What to write instead of a function `name` of the type `owner`, if another language has it.
pub(super) fn advice(owner: &str, name: &str) -> Option<&'static str> {
    let known = if owner == "String" {
        TEXT
    } else if owner == "List" || owner.starts_with("Array") {
        ITEMS
    } else {
        return None;
    };
    let found = known.iter().find(|(names, _)| names.contains(&name));
    found.map(|(_, advice)| *advice)
}
