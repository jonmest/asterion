//! Functions of other languages that no single function does here, and what to write instead. The
//! others are in the comments of the library, as `/// also: drop` (MOD-32).

/// Functions of arrays and lists.
const ITEMS: &[(&[&str], &str)] = &[(
    &["for_each", "foreach", "each"],
    "to do something with each element, write `for item in items { ... }`",
)];

/// Functions of text.
const TEXT: &[(&[&str], &str)] = &[
    (
        &["slice", "substring", "substr"],
        "a part of a text is `text.skip(from).take(count)`, counted in characters",
    ),
    (
        &["index_of", "find"],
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
    let name = &*asterion_resolve::snake_case(name);
    let found = known.iter().find(|(names, _)| names.contains(&name));
    found.map(|(_, advice)| *advice)
}
