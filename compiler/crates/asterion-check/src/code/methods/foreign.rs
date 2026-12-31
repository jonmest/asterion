//! Functions of other languages that no single function does here, and what to write instead. The
//! others are in the comments of the library, as `/// also: drop` (MOD-32).

use asterion_resolve::Primitive;

/// Functions of everything with elements.
const ITEMS: &[(&[&str], &str)] = &[
    (
        &["for_each", "foreach", "each"],
        "to do something with each element, write `for item in items { ... }`",
    ),
    (
        &["iter", "into_iter", "stream"],
        "this call is not needed: write `for item in items { ... }`, or call functions such as \
         `map` on the value itself",
    ),
];

/// Functions of arrays that change them in other languages.
const ARRAYS: &[(&[&str], &str)] = &[
    (
        &["pop", "pop_back", "remove_last"],
        "the last element is `items.last()`, and `items = items.skip_last(1)` takes it away",
    ),
    (
        &["shift", "pop_front", "remove_first"],
        "the first element is `items.first()`, and `items.skip(1)` gives the others; `Queue` of \
         `std/core/queue` takes elements from the front without a copy",
    ),
    (
        &["unshift", "prepend", "push_front"],
        "`items.insert(0, item)` puts an element before all others, which moves them",
    ),
    (
        &["swap"],
        "keep one of them: `let first = items[a]`, then `items[a] = items[b]`, and `items[b] = first`",
    ),
    (&["clear"], "an empty array is `[]`, as in `items = []`"),
    (
        &["average", "mean"],
        "the mean of an array of `f64` is `items.sum() / items.len().to_f64()`",
    ),
    (
        &["none", "reject", "filter_not", "remove_if"],
        "write the opposite: `!items.any(fn(item) ...)`, or `items.filter(fn(item) !...)`",
    ),
    (
        &["compact"],
        "`items.filter_map(fn(item) item)` gives the values of the elements that are `Some`",
    ),
    (
        &["to_set"],
        "a set of the elements is `Set.from_array(items)`",
    ),
    (
        &["to_map"],
        "a map of pairs is `Map.from_array(pairs)`, and `items.index_by(fn(item) ...)` finds each \
         element by a key",
    ),
    (
        &["unzip"],
        "the first ones are `pairs.map(fn((one, _)) one)`, and the second ones \
         `pairs.map(fn((_, other)) other)`",
    ),
    (
        &["starts_with"],
        "compare the first elements: `items.take(others.len()) == others`",
    ),
    (
        &["binary_search"],
        "a `Set` or a `Map` finds a value without looking at each one: `set.contains(item)`",
    ),
    (
        &["to_list"],
        "a list of the elements is `List.from_array(items)`, with `List` of `std/core/list`",
    ),
    (
        &["split_at"],
        "the two parts are `items.take(count)` and `items.skip(count)`",
    ),
    (
        &["sum_by"],
        "the sum of what each element has is `items.map(fn(item) ...).sum()`",
    ),
    (
        &["get_or"],
        "the element or a default is `items.get(position).unwrap_or(default)`",
    ),
    (
        &["shuffle", "shuffled"],
        "for a random order, write `random.shuffle(items)`, with `import std/system/random`",
    ),
    (
        &["find_last", "rfind", "last_index_of", "rposition"],
        "the last one that meets a condition is `items.reverse().find(fn(item) ...)`",
    ),
    (
        &["is_sorted"],
        "compare the array with the sorted one: `items == items.sort()`",
    ),
    (
        &["rotate", "rotate_left"],
        "the first elements after the others are `items.skip(count).concat(items.take(count))`",
    ),
    (
        &["step_by", "every_nth"],
        "a range has steps: `(0..items.len()).step_by(size).map(fn(position) items[position])`",
    ),
];

/// Functions of maps.
const MAPS: &[(&[&str], &str)] = &[
    (
        &["for_each", "foreach", "each"],
        "to do something with each entry, write `for (key, value) in map { ... }`",
    ),
    (
        &[
            "setdefault",
            "set_default",
            "get_or_insert",
            "compute_if_absent",
        ],
        "`map.update(key, fn(old) old.unwrap_or(value))` puts a value where there is none",
    ),
    (
        &["sort", "sorted", "sort_by"],
        "a map is always in the order of its keys, and `map.to_array().sort_by(fn((_, value)) value)` \
         is an array in the order of the values",
    ),
    (
        &["map_keys", "filter_keys", "filter_values", "invert"],
        "an entry is a pair: `map.filter(fn((key, value)) ...)` gives a map, and \
         `Map.from_array(map.map(fn((key, value)) ...))` one of other pairs",
    ),
    (
        &["contains_value", "has_value", "value_exists"],
        "ask each entry: `map.any(fn((_, value)) value == wanted)`",
    ),
    (
        &["find_key", "key_of"],
        "the first entry that meets a condition is `map.find(fn((key, value)) ...)`, a pair",
    ),
    (
        &[
            "first",
            "last",
            "pop_first",
            "pop_min",
            "pop_last",
            "pop_max",
            "popitem",
        ],
        "a `SortedMap` has `first()` and `last()`, with `import std/core/sorted_map (SortedMap)`; for a \
         single look, `map.keys().first()` is the smallest key",
    ),
    (&["clear"], "an empty map is `Map.new()`"),
];

/// Functions of sets.
const SETS: &[(&[&str], &str)] = &[
    (
        &["first", "last", "pop", "pop_first", "pop_min"],
        "a `SortedSet` has `first()` and `last()`, with `import std/core/sorted_set (SortedSet)`; for a \
         single look, `set.to_array().first()` is the smallest element",
    ),
    (
        &["is_superset", "superset", "contains_all"],
        "ask the other one: `other.is_subset(set)`",
    ),
    (
        &["symmetric_difference"],
        "the elements that only one has are `one.difference(other).union(other.difference(one))`",
    ),
    (&["clear"], "an empty set is `Set.new()`"),
];

/// Ways to make an array.
const NEW_ARRAYS: &[(&[&str], &str)] = &[(
    &[
        "new",
        "make",
        "init",
        "generate",
        "with_len",
        "with_capacity",
    ],
    "an empty array is `[]`, `Array.repeat(item, count)` repeats one element, and \
     `(0..count).map(fn(position) ...)` makes each one",
)];

/// Functions of values that may be missing.
const OPTIONS: &[(&[&str], &str)] = &[
    (
        &["map_or"],
        "for the changed value or a default, write `value.map(change).unwrap_or(default)`",
    ),
    (
        &["is_some_and", "contains", "exists"],
        "compare the option: `value == Some(other)`, or ask `value.filter(condition).is_some()`",
    ),
];

/// Functions of characters.
const CHARACTERS: &[(&[&str], &str)] = &[
    (
        &["is_upper", "is_uppercase", "is_capital"],
        "to ask whether it is a capital letter, write `letter.to_lower() != letter`",
    ),
    (
        &["is_lower", "is_lowercase"],
        "to ask whether it is a small letter, write `letter.is_letter() && letter.to_lower() == \
         letter`",
    ),
    (
        &["is_alphanumeric", "isalnum"],
        "write both questions: `character.is_letter() || character.is_digit()`",
    ),
    (
        &["to_int", "to_i32", "to_u32"],
        "`character.to_digit()` gives the value of a digit, and `character.code()` the number in Unicode",
    ),
];

/// Functions of text.
const TEXT: &[(&[&str], &str)] = &[
    (
        &["slice", "substring", "substr"],
        "a part of a text is `text.skip(from).take(count)`, counted in characters",
    ),
    (
        &["index_of", "find", "splitn"],
        "`text.contains(part)` says whether a part is there, and `text.split_once(part)` gives \
         what is before and after it",
    ),
    (
        &["last_index_of", "rfind", "rindex"],
        "`text.split_last(part)` gives what is before and after the last one",
    ),
    (
        &["count"],
        "the number of characters is `text.char_len()`, and `text.split(part).len() - 1` says how \
         many times a part is in it",
    ),
    (
        &["capitalize", "title", "titlecase"],
        "to begin with a capital letter, write `\"${text.take(1).to_upper()}${text.skip(1)}\"`",
    ),
    (
        &[
            "is_digit",
            "isdigit",
            "is_numeric",
            "isnumeric",
            "is_alpha",
            "isalpha",
            "is_letter",
        ],
        "ask each character, as in `text.chars().all(Char.is_digit)`",
    ),
    (
        &["equals_ignore_case", "eq_ignore_case"],
        "compare both in small letters: `one.to_lower() == other.to_lower()`",
    ),
    (
        &["first"],
        "the characters are an array: `text.chars().first()`, and `text.take(1)` is a text",
    ),
    (
        &["last"],
        "the characters are an array: `text.chars().last()`",
    ),
    (
        &["new", "from", "with_capacity"],
        "an empty text is `\"\"`, and that of a value is `\"${value}\"`",
    ),
    (
        &["match", "matches", "test"],
        "a pattern looks at a text: `regex\"[0-9]+\".is_match(text)`, with `import std/text/regex`",
    ),
    (&["join"], "an array of texts has it: `names.join(\", \")`"),
    (
        &["char_at", "at", "get", "nth"],
        "the characters are `text.chars()`, an array: `text.chars().get(position)` is one of them",
    ),
    (
        &["reverse", "reversed"],
        "the characters in the other order are `String.from_chars(text.chars().reverse())`",
    ),
    (
        &["to_i32", "to_i64", "to_int", "parse_int", "parse"],
        "to read a number, write `i32.parse(text)?`, which fails if the text is not a number",
    ),
    (
        &["to_f64", "to_float"],
        "to read a number, write `f64.parse(text)?`, which fails if the text is not a number",
    ),
    (
        &["concat", "push", "append", "push_str"],
        "texts are joined as in `\"${first}${second}\"`",
    ),
];

/// Functions of numbers.
const NUMBERS: &[(&[&str], &str)] = &[(
    &["with_places", "round_to", "format", "to_precision"],
    "a text with two decimal places is `value.to_fixed(2)`, for an `f64` or a `Decimal`",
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
    } else if owner == "Char" {
        &[CHARACTERS]
    } else if owner == "Set" {
        &[ITEMS, SETS]
    } else if ["List", "Queue", "SortedMap", "SortedSet"].contains(&owner) {
        &[ITEMS]
    } else if owner == "Map" {
        &[MAPS, ITEMS]
    } else if owner.starts_with("Array") {
        &[ITEMS, ARRAYS, NEW_ARRAYS]
    } else if owner == "Time" {
        &[TIME]
    } else if owner == "Option" {
        &[OPTIONS]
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
