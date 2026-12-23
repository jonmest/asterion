//! Functions of other languages that no single function does here, and what to write instead. The
//! others are in the comments of the library, as `/// also: drop` (MOD-32).

use asterion_resolve::Primitive;

/// Functions of arrays and lists.
const ITEMS: &[(&[&str], &str)] = &[(
    &["for_each", "foreach", "each"],
    "to do something with each element, write `for item in items { ... }`",
)];

/// Ways to make an array.
const NEW_ARRAYS: &[(&[&str], &str)] = &[(
    &["new", "make", "init", "generate", "with_len"],
    "an empty array is `[]`, `Array.repeat(item, count)` repeats one element, and \
     `(0..count).map(fn(position) ...)` makes each one",
)];

/// Functions of ranges.
const RANGE: &[(&[&str], &str)] = &[(
    &[
        "chunks",
        "enumerate",
        "first",
        "is_empty",
        "last",
        "len",
        "max",
        "min",
        "position",
        "skip",
        "sort",
        "sort_by",
        "sum",
        "take",
        "to_list",
        "zip",
    ],
    "an array has more functions: write `(0..10).to_array()` first",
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

/// Functions of numbers.
const NUMBERS: &[(&[&str], &str)] = &[(
    &["to_fixed", "round_to", "format", "to_precision"],
    "a text with two decimal places is `value.with_places(2)`, for an `f64` or a `Decimal`",
)];

/// Functions of moments.
const TIME: &[(&[&str], &str)] = &[(
    &[
        "year", "month", "day", "weekday", "hour", "minute", "second", "date", "time",
    ],
    "what calendars and clocks show at a moment depends on the zone: `time.to_local(zone)` has a \
     `date` and a `time`",
)];

/// What to write instead of a function `name` of the type `owner`, if another language has it.
pub(super) fn advice(owner: &str, name: &str) -> Option<&'static str> {
    let known: &[&[_]] = if owner == "String" {
        &[TEXT]
    } else if owner == "List" {
        &[ITEMS]
    } else if owner.starts_with("Array") {
        &[ITEMS, NEW_ARRAYS]
    } else if owner == "Time" {
        &[TIME]
    } else if owner == "Range" {
        &[RANGE]
    } else if Primitive::named(owner).is_some_and(Primitive::is_number) {
        &[NUMBERS]
    } else {
        return None;
    };
    let name = &*asterion_resolve::snake_case(name);
    let mut known = known.iter().copied().flatten();
    let found = known.find(|(names, _)| names.contains(&name));
    found.map(|(_, advice)| *advice)
}
