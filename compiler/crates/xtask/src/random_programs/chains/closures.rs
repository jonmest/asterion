//! The closures of the chains.

use super::pick;
use crate::random_programs::numbers::Random;

/// What the elements of an array are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Element {
    Number,
    /// Two numbers.
    Pair,
    /// A position and a number.
    Placed,
    Text,
    Item,
}

/// Some code for an element.
#[derive(Debug, Default)]
pub(super) struct Code {
    pub(super) text: String,
    /// Whether it can fail, so that the call that gets it needs a `?`.
    pub(super) fails: bool,
}

impl Element {
    /// The parameter of a closure for it.
    pub(super) fn pattern(self) -> &'static str {
        match self {
            Self::Number => "n",
            Self::Pair | Self::Placed => "(n, m)",
            Self::Text => "t",
            Self::Item => "item",
        }
    }

    /// A number from an element whose parts have the names of the pattern.
    fn number(self, rng: &mut Random) -> &'static str {
        match self {
            Self::Number => "n",
            Self::Pair => pick(rng, &["n", "m", "(n + m)", "(n - m)"]),
            Self::Placed => pick(rng, &["m", "n.to_i64()", "(n.to_i64() * m)"]),
            Self::Text => "t.byte_len().to_i64()",
            Self::Item => "item.count",
        }
    }
}

/// Code that gives a number for an element. At the depth 0, it has no other chain in it.
pub(super) fn number(rng: &mut Random, element: Element, depth: u32) -> Code {
    let of = element.number(rng);
    let small = rng.range(-3, 9);
    let (text, fails) = match rng.below(26) {
        0..3 => (format!("{of} + {small}"), false),
        3..6 => (format!("{of} * 3"), false),
        6 => (format!("{of} * {of}"), false),
        7 => (format!("0 - {of}"), false),
        8 => (format!("100 / ({of} - {small})"), false),
        9 => (format!("{of} % 5"), false),
        10 => (
            format!("if {of} > {small} {{ {of} - 1 }} else {{ 2 }}"),
            false,
        ),
        11 => (format!("picky({of})"), false),
        12 => (format!("deep({of} % 4)"), false),
        13 => (format!("a[({of} % 9).to_usize()]"), false),
        14 | 15 => (format!("{{ seen += 1; {of} + seen }}"), false),
        16 => (format!("{{ other = other + {of}; {of} }}"), false),
        17 => (format!("{{ seen = other; {of} }}"), false),
        18 => (format!("{{ print_line(\"one ${{{of}}}\"); {of} }}"), false),
        19 => (format!("Note.note({of} % 6)"), false),
        20 => (format!("half({of})?"), true),
        21 if depth > 0 => (format!("b.map(fn(k) k + {of}).sum()"), false),
        22 if depth > 0 => (format!("doubled(b).fold(0, fn(s, k) s + k - {of})"), false),
        23 if depth > 0 => (format!("total(a.filter(fn(k) k != {of}))"), false),
        24 if depth > 0 => {
            let inner =
                format!("for k in b.map(fn(k) k * 2) {{ if k == {of} {{ break }}; sum += k }}");
            (format!("{{ let mut sum: i64 = 0; {inner}; sum }}"), false)
        }
        _ => (of.to_owned(), false),
    };
    Code { text, fails }
}

/// Code that says yes or no for an element.
pub(super) fn condition(rng: &mut Random, element: Element, depth: u32) -> Code {
    if element == Element::Text && rng.below(2) == 0 {
        return Code {
            text: format!("t != \"t{}\"", rng.below(6)),
            fails: false,
        };
    }
    let Code { text, fails } = number(rng, element, depth);
    let value = if text.starts_with('{') || text.starts_with("if") {
        format!("if true {{ {text} }} else {{ 0 }}")
    } else {
        text
    };
    let compared = pick(rng, &["> 2", "< 6", "!= 4", "== 3", ">= 0", "% 2 == 0"]);
    Code {
        text: format!("{{ let found: i64 = {value}; found {compared} }}"),
        fails,
    }
}
