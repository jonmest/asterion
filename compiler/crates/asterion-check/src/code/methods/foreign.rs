//! Names that functions have in other languages, and what to write instead.

use asterion_resolve::Primitive;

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
    (
        &["unique", "uniq", "nub", "dedup"],
        "the elements without repeats are `items.distinct()`",
    ),
    (
        &["frequencies", "tally", "counts", "value_counts"],
        "how many elements there are of each kind is `items.count_by(fn(item) ...)`",
    ),
    (
        &[
            "batched",
            "chunk",
            "chunked",
            "each_slice",
            "split_every",
            "in_groups_of",
        ],
        "groups of a size are `items.chunks(size)`",
    ),
    (
        &["windowed", "sliding", "pairwise", "each_cons"],
        "elements next to each other are `items.windows(size)`",
    ),
    (&["drop"], "write `items.skip(count)`"),
    (
        &["drop_while", "dropWhile"],
        "write `items.skip_while(fn(item) ...)`",
    ),
    (&["sorted", "order"], "write `items.sort()`"),
];

/// Ways to make an array.
const NEW_ARRAYS: &[(&[&str], &str)] = &[(
    &[
        "new",
        "filled",
        "fill",
        "make",
        "init",
        "generate",
        "replicate",
        "with_len",
    ],
    "an empty array is `[]`, `Array.repeat(item, count)` repeats one element, and \
     `(0..count).map(fn(position) ...)` makes each one",
)];

/// Functions of ranges.
const RANGE: &[(&[&str], &str)] = &[
    (
        &["rev", "reversed", "down", "backwards"],
        "write `(0..10).reverse()`",
    ),
    (&["step", "by", "every"], "write `(0..10).step_by(2)`"),
    (
        &[
            "count",
            "enumerate",
            "filter_map",
            "find",
            "flat_map",
            "fold",
            "is_empty",
            "len",
            "position",
            "reduce",
            "sum",
            "to_list",
            "zip",
        ],
        "an array has more functions: write `(0..10).to_array()` first",
    ),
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
        &["split_whitespace", "fields", "split_words", "tokenize"],
        "write `text.words()`",
    ),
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

/// Functions of numbers.
const NUMBERS: &[(&[&str], &str)] = &[
    (
        &["to_fixed", "toFixed", "round_to", "format", "to_precision"],
        "a text with two decimal places is `value.with_places(2)`",
    ),
    (
        &["MAX", "MAX_VALUE", "max_value", "maximum"],
        "the largest value is `i32.largest()`",
    ),
    (
        &["MIN", "MIN_VALUE", "min_value", "minimum"],
        "the smallest value is `i32.smallest()`",
    ),
    (&["PI"], "write `f64.pi()`"),
    (
        &["hex", "to_radix", "to_string_radix"],
        "the number in hexadecimal digits is `value.to_hex()`",
    ),
    (
        &["from_hex", "from_str_radix"],
        "hexadecimal digits are read with `i32.parse_hex(text)`",
    ),
];

/// Functions of exact numbers.
const DECIMALS: &[(&[&str], &str)] = &[
    (
        &["to_f64", "to_float", "to_double"],
        "not every `Decimal` is exactly an `f64`, so write `value.round_to_f64()`, which gives the \
         nearest one",
    ),
    (
        &["div", "divide", "divided_by"],
        "a division says how many decimal places it keeps: `value.divided(divisor, 2)`",
    ),
    (
        &["to_fixed", "toFixed", "round_to", "format"],
        "a text with two decimal places is `value.with_places(2)`",
    ),
];

/// What to write instead of a function `name` of the type `owner`, if another language has it.
pub(super) fn advice(owner: &str, name: &str) -> Option<&'static str> {
    let known: &[&[_]] = if owner == "String" {
        &[TEXT]
    } else if owner == "List" {
        &[ITEMS]
    } else if owner.starts_with("Array") {
        &[ITEMS, NEW_ARRAYS]
    } else if owner == "Range" {
        &[RANGE]
    } else if owner == "Decimal" {
        &[DECIMALS]
    } else if Primitive::named(owner).is_some_and(Primitive::is_number) {
        &[NUMBERS]
    } else {
        return None;
    };
    let mut known = known.iter().copied().flatten();
    let found = known.find(|(names, _)| names.contains(&name));
    found.map(|(_, advice)| *advice)
}
