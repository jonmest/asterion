//! What a function can give back.

use super::super::numbers::Random;

/// A type of results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Pair,
    Deep,
    Shape,
    Tuple,
    /// `Option[(i64, String)]`.
    Maybe,
    /// `Option[i64]`.
    Number,
    /// `Result[Pair, String]`.
    Result,
}

const ALL: [Kind; 7] = [
    Kind::Pair,
    Kind::Deep,
    Kind::Shape,
    Kind::Tuple,
    Kind::Maybe,
    Kind::Number,
    Kind::Result,
];

impl Kind {
    pub(super) fn any(rng: &mut Random) -> Self {
        let position = usize::try_from(rng.below(7)).unwrap_or(0);
        ALL.get(position).copied().unwrap_or(Kind::Pair)
    }

    pub(super) fn type_text(self) -> &'static str {
        match self {
            Kind::Pair => "Pair",
            Kind::Deep => "Deep",
            Kind::Shape => "Shape",
            Kind::Tuple => "(i64, String)",
            Kind::Maybe => "Option[(i64, String)]",
            Kind::Number => "Option[i64]",
            Kind::Result => "Result[Pair, String]",
        }
    }

    pub(super) fn show(self) -> &'static str {
        match self {
            Kind::Pair => "show_pair",
            Kind::Deep => "show_deep",
            Kind::Shape => "show_shape",
            Kind::Tuple => "show_tuple",
            Kind::Maybe => "show_maybe",
            Kind::Number => "show_number",
            Kind::Result => "show_result",
        }
    }

    /// A new value of a number and a text.
    pub(super) fn new_value(self, rng: &mut Random, number: &str, text: &str) -> String {
        let pair = format!("Pair {{ count: {number}, name: {text} }}");
        match self {
            Kind::Pair => pair,
            Kind::Deep => format!("Deep {{ pair: {pair}, last: {number} + 1 }}"),
            Kind::Shape => match rng.below(5) {
                0 => "Nothing".to_owned(),
                1 => format!("One({number})"),
                2 => format!("Named({text})"),
                3 => format!("Both({number}, {text})"),
                _ => format!("Other({text}, {number})"),
            },
            Kind::Tuple => match rng.below(3) {
                0 => format!("turned(({text}, {number}))"),
                _ => format!("({number}, {text})"),
            },
            Kind::Maybe => match rng.below(4) {
                0 => "None".to_owned(),
                1 => format!("wrapped(({number}, {text}), {number} % 2 == 0)"),
                _ => format!("Some(({number}, {text}))"),
            },
            Kind::Number => match rng.below(4) {
                0 => "None".to_owned(),
                1 => format!("wrapped({number}, {number} % 3 == 0)"),
                _ => format!("Some({number})"),
            },
            Kind::Result => match rng.below(3) {
                0 => format!("Err({text})"),
                _ => format!("Ok({pair})"),
            },
        }
    }

    /// Statements that open a value and take a number and a text out of it.
    pub(super) fn opened(self, value: &str) -> String {
        let (number, text) = match self {
            Kind::Pair => return format!("  n = small(n + {value}.count)\n  t = {value}.name\n"),
            Kind::Deep => {
                return format!(
                    "  n = small(n + {value}.last + {value}.pair.count)\n  t = {value}.pair.name\n"
                );
            }
            Kind::Tuple => {
                return format!("  let (a, b) = {value}\n  n = small(n + a)\n  t = b\n");
            }
            Kind::Shape => {
                return format!(
                    "  match {value} {{\n    Nothing => n += 1\n    One(a) => n = small(n + a)\n    \
                     Named(b) => t = b\n    Both(a, b) => {{ n = small(n + a); t = b }}\n    \
                     Other(b, a) => {{ t = b; n = small(n - a) }}\n  }}\n"
                );
            }
            Kind::Maybe => (
                "Some((a, b)) => { n = small(n + a); t = b }",
                "None => n -= 1",
            ),
            Kind::Number => ("Some(a) => n = small(n + a)", "None => t = \"none\""),
            Kind::Result => (
                "Ok(p) => { n = small(n + p.count); t = p.name }",
                "Err(e) => t = e",
            ),
        };
        format!("  match {value} {{\n    {number}\n    {text}\n  }}\n")
    }
}
