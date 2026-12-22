//! Which modules of the standard library a program needs.

use std::collections::{BTreeMap, BTreeSet};

use super::{files, indexes};

/// The modules that code can use without an import: those of the types and functions that every
/// module has.
const ALWAYS: [&str; 27] = [
    "prelude",
    "std/array",
    "std/char",
    "std/console",
    "std/debug",
    "std/f32",
    "std/f64",
    "std/i16",
    "std/i32",
    "std/i64",
    "std/i8",
    "std/list",
    "std/map",
    "std/number",
    "std/option",
    "std/ordering",
    "std/range",
    "std/result",
    "std/set",
    "std/string",
    "std/testing",
    "std/u16",
    "std/u32",
    "std/u64",
    "std/u8",
    "std/usize",
    "std/async",
];

/// The modules that `deriving` uses for a trait, also without an import.
const DERIVED: &[(&str, &str)] = &[
    ("Arbitrary", "std/property"),
    ("Arguments", "std/args"),
    ("Codec", "std/json"),
    ("Decode", "std/json"),
    ("Encode", "std/json"),
    ("FromAttribute", "std/dynamo"),
    ("FromColumn", "std/database/types"),
    ("FromCsv", "std/csv"),
    ("FromField", "std/csv"),
    ("FromRow", "std/database"),
    ("Remote", "std/async"),
    ("Remote", "std/http"),
    ("Remote", "std/remote"),
    ("ToAttribute", "std/dynamo"),
    ("ToPart", "std/database"),
];

/// The modules of their own that types of another module have (MOD-19), which code that has such a
/// type can use without an import.
const OF_TYPES: &[(&str, &str)] = &[
    ("std/clock", "std/duration"),
    ("std/date", "std/date_time"),
    ("std/date", "std/time_of_day"),
];

/// The modules that files with these texts can reach. It looks at the lines that begin with
/// `import`, so it can name a module too many, for example from a comment. With a module too few, a
/// right program would have an error, so [`DERIVED`] has every name that needs one. A module whose
/// names an index passes on brings that index along, which has the other functions of its types.
pub(crate) fn reached<'text>(texts: impl Iterator<Item = &'text str>) -> BTreeSet<&'static str> {
    let all: BTreeMap<&str, (&'static str, &str)> = files::library()
        .map(|(module, text)| (module, (module, text)))
        .collect();
    let indexes = indexes::of_modules(all.values().copied());
    let mut left: Vec<&str> = ALWAYS.to_vec();
    for text in texts {
        left.extend(imports(text));
        let derived = DERIVED.iter().filter(|(name, _)| text.contains(name));
        left.extend(derived.map(|(_, module)| *module));
    }
    let mut reached = BTreeSet::new();
    while let Some(module) = left.pop() {
        if let Some((module, text)) = all.get(module)
            && reached.insert(*module)
        {
            left.extend(imports(text));
            let of_types = OF_TYPES.iter().filter(|(home, _)| home == module);
            left.extend(of_types.map(|(_, own)| *own));
            left.extend(indexes.get(*module).into_iter().flatten());
        }
    }
    reached
}

/// The paths after `import` at the start of a line, also after `pub` or `pub(pkg)`.
fn imports(text: &str) -> impl Iterator<Item = &str> {
    text.lines().filter_map(|line| {
        let mut words = line
            .split_whitespace()
            .skip_while(|word| word.starts_with("pub"));
        (words.next() == Some("import")).then(|| words.next())?
    })
}
