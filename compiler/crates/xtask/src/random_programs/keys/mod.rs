//! Random programs that sort values and use them as keys of maps (TYP-25, TYP-91).
//!
//! The values are of random types with a derived order: records, variants, tuples, and arrays, inside of each other. A
//! program compares every sort, set, and map with what `<` and `==` say, and writes them for the other target.

use std::fmt::Write as _;

use super::numbers::Random;

/// The functions and types that every program has.
const HELPERS: &str = include_str!("helpers.txt");

/// How many types a program declares.
const TYPES: usize = 4;

/// The type of a part of a value.
#[derive(Debug, Clone)]
enum Part {
    /// One of the library or the helpers, with a few of its values. Some of them are equal.
    Known(&'static str, &'static [&'static str]),
    Pair(Box<Part>, Box<Part>),
    Array(Box<Part>),
    Option(Box<Part>),
    /// A type that the program declared before.
    Declared(usize),
}

/// A type that the program declares: the parts of each of its variants. A record has only one.
struct Declared {
    is_record: bool,
    variants: Vec<Vec<Part>>,
}

const KNOWN: [(&str, &[&str]); 12] = [
    ("i8", &["-128", "-1", "0", "1", "127"]),
    ("i32", &["-7", "0", "3", "3", "2147483647"]),
    ("i64", &["-9223372036854775807", "-1", "0", "5"]),
    (
        "u64",
        &["0", "1", "9223372036854775808", "18446744073709551615"],
    ),
    ("usize", &["0", "2", "9007199254740991"]),
    ("Bool", &["true", "false"]),
    ("Char", &["'a'", "'Z'", "'é'", "'😀'"]),
    (
        "f64",
        &[
            "0.0",
            "(-0.0)",
            "1.5",
            "(-2.5)",
            "(0.0 / 0.0)",
            "(1.0 / 0.0)",
        ],
    ),
    (
        "f32",
        &[
            "0.0f32",
            "(-0.0f32)",
            "0.1f32",
            "(-1.0f32)",
            "(0.0f32 / 0.0f32)",
        ],
    ),
    (
        "String",
        &["\"\"", "\"a\"", "\"b\"", "\"a longer text\"", "\"é\""],
    ),
    (
        "Name",
        &[
            "Name { text: \"ada\" }",
            "Name { text: \"Ada\" }",
            "Name { text: \"bo\" }",
        ],
    ),
    (
        "Tree",
        &[
            "Leaf",
            "Node(Leaf, 1, Leaf)",
            "Node(Leaf, 1, Node(Leaf, 2, Leaf))",
        ],
    ),
];

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0x6e75);
    let mut text = HELPERS.to_owned();
    let mut types: Vec<Declared> = Vec::new();
    let mut body = String::new();
    for number in 0..TYPES {
        let declared = declare(&mut rng, number);
        write_type(&mut text, number, &declared);
        types.push(declared);
        let ty = Part::Declared(number);
        // A map with more than 16 keys finds them by their hashes.
        let count = 3 + rng.below(80);
        let values: Vec<String> = (0..count).map(|_| value(&mut rng, &types, &ty)).collect();
        writeln!(body, "  check(\"T{number}\", [{}])", values.join(", ")).ok();
    }
    write!(text, "\nfn main() -> Unit does Console {{\n{body}}}\n").ok();
    text
}

/// A number below `end` as a position.
fn below(rng: &mut Random, end: usize) -> usize {
    let end = u64::try_from(end).unwrap_or(1);
    usize::try_from(rng.below(end)).unwrap_or(0)
}

/// One of these, if there are any.
fn one_of<'all, T>(rng: &mut Random, all: &'all [T]) -> Option<&'all T> {
    all.get(below(rng, all.len()))
}

/// A new type, which can have those with a number below `known` inside.
fn declare(rng: &mut Random, known: usize) -> Declared {
    let is_record = rng.below(2) == 0;
    let variants = if is_record { 1 } else { 2 + below(rng, 3) };
    let parts = |rng: &mut Random, at: usize| {
        // The first variant has no parts, as often in programs.
        let count = if is_record || at > 0 {
            1 + below(rng, 3)
        } else {
            0
        };
        (0..count).map(|_| part(rng, known, 2)).collect()
    };
    Declared {
        is_record,
        variants: (0..variants).map(|at| parts(rng, at)).collect(),
    }
}

/// A type for a part. `depth` says how many more can be inside of it.
fn part(rng: &mut Random, known: usize, depth: u32) -> Part {
    let inside = |rng: &mut Random| Box::new(part(rng, known, depth.saturating_sub(1)));
    match rng.below(if depth == 0 { 7 } else { 12 }) {
        7 | 8 => Part::Pair(inside(rng), inside(rng)),
        9 | 10 => Part::Array(inside(rng)),
        11 => Part::Option(inside(rng)),
        5 | 6 if known > 0 => Part::Declared(below(rng, known)),
        _ => {
            // The last two are compared by calls, and so is all that has them inside: they come less often.
            let count = if rng.below(8) == 0 {
                KNOWN.len()
            } else {
                KNOWN.len() - 2
            };
            let known = KNOWN.get(below(rng, count));
            known.map_or(Part::Known("Bool", &["true"]), |(name, values)| {
                Part::Known(name, values)
            })
        }
    }
}

fn name(part: &Part) -> String {
    match part {
        Part::Known(name, _) => (*name).to_owned(),
        Part::Pair(first, second) => format!("({}, {})", name(first), name(second)),
        Part::Array(element) => format!("Array[{}]", name(element)),
        Part::Option(some) => format!("Option[{}]", name(some)),
        Part::Declared(number) => format!("T{number}"),
    }
}

fn write_type(text: &mut String, number: usize, declared: &Declared) {
    let mut all = Vec::new();
    for (at, parts) in declared.variants.iter().enumerate() {
        let names: Vec<String> = parts.iter().map(name).collect();
        all.push(if declared.is_record {
            let fields = (0..).zip(&names);
            let fields: Vec<String> = fields.map(|(at, ty)| format!("p{at}: {ty}")).collect();
            format!("{{ {} }}", fields.join(", "))
        } else if names.is_empty() {
            format!("V{number}{at}")
        } else {
            format!("V{number}{at}({})", names.join(", "))
        });
    }
    let all = all.join(" | ");
    writeln!(text, "\ntype T{number} = {all} deriving (Eq, Ord, Debug)").ok();
}

/// A value of a type.
fn value(rng: &mut Random, types: &[Declared], ty: &Part) -> String {
    match ty {
        Part::Known(_, values) => one_of(rng, values).copied().unwrap_or("0").to_owned(),
        Part::Pair(first, second) => {
            let first = value(rng, types, first);
            format!("({first}, {})", value(rng, types, second))
        }
        Part::Array(element) => {
            let count = below(rng, 4);
            let elements: Vec<String> = (0..count).map(|_| value(rng, types, element)).collect();
            format!("[{}]", elements.join(", "))
        }
        Part::Option(_) if rng.below(3) == 0 => "None".to_owned(),
        Part::Option(some) => format!("Some({})", value(rng, types, some)),
        Part::Declared(number) => types
            .get(*number)
            .map_or_else(String::new, |own| declared_value(rng, types, *number, own)),
    }
}

/// A value of the declared type with a number.
fn declared_value(rng: &mut Random, types: &[Declared], number: usize, own: &Declared) -> String {
    let at = below(rng, own.variants.len());
    let parts = own.variants.get(at).map_or(&[][..], Vec::as_slice);
    let parts: Vec<String> = parts.iter().map(|ty| value(rng, types, ty)).collect();
    if own.is_record {
        let fields = (0..).zip(&parts);
        let fields: Vec<String> = fields.map(|(at, own)| format!("p{at}: {own}")).collect();
        format!("T{number} {{ {} }}", fields.join(", "))
    } else if parts.is_empty() {
        format!("V{number}{at}")
    } else {
        format!("V{number}{at}({})", parts.join(", "))
    }
}
