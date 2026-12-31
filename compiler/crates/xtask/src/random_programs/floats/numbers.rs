//! Expressions that give a number with a point, or that ask something about one.

use super::super::numbers::Random;

/// Which of the two types a number has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Width {
    /// `f64`.
    Wide,
    /// `f32`.
    Narrow,
}

const WIDE: [&str; 16] = [
    "0.0",
    "(-0.0)",
    "1.0",
    "(-1.0)",
    "0.1",
    "1.5",
    "(-2.5)",
    "0.5",
    "(1.0 / 0.0)",
    "(-1.0 / 0.0)",
    "(0.0 / 0.0)",
    "1e308",
    "5e-324",
    "4503599627370495.5",
    "(-9007199254740993.0)",
    "123456.789",
];

const NARROW: [&str; 16] = [
    "0.0f32",
    "(-0.0f32)",
    "1.0f32",
    "(-1.0f32)",
    "0.1f32",
    "1.5f32",
    "(-2.5f32)",
    "0.5f32",
    "(1.0f32 / 0.0f32)",
    "(-1.0f32 / 0.0f32)",
    "(0.0f32 / 0.0f32)",
    "3e38f32",
    "1e-45f32",
    "8388607.5f32",
    "(-16777216.0f32)",
    "123.456f32",
];

fn one_of(rng: &mut Random, all: &[&'static str]) -> &'static str {
    let count = u64::try_from(all.len()).unwrap_or(0);
    let position = usize::try_from(rng.below(count)).unwrap_or(0);
    all.get(position).copied().unwrap_or("0.0")
}

/// A number that the program says.
pub(super) fn literal(rng: &mut Random, width: Width) -> &'static str {
    match width {
        Width::Wide => one_of(rng, &WIDE),
        Width::Narrow => one_of(rng, &NARROW),
    }
}

fn leaf(rng: &mut Random, width: Width) -> &'static str {
    if rng.below(3) == 0 {
        return literal(rng, width);
    }
    match width {
        Width::Wide => one_of(rng, &["w0", "w1", "w0", "w1", "pair.wide", "ws[1]"]),
        Width::Narrow => one_of(rng, &["n0", "n1", "n0", "n1", "pair.narrow", "ns[1]"]),
    }
}

/// An expression that gives a number of a type.
pub(super) fn number(rng: &mut Random, width: Width, depth: u32) -> String {
    if depth == 0 {
        return leaf(rng, width).to_owned();
    }
    let a = number(rng, width, depth - 1);
    match rng.below(12) {
        0..=4 => {
            let b = number(rng, width, depth - 1);
            let operator = one_of(rng, &["+", "-", "*", "/", "%", "+", "-", "*"]);
            format!("({a} {operator} {b})")
        }
        5 => format!("(-{a})"),
        6 => {
            let function = one_of(rng, &["sqrt", "abs", "floor", "ceil", "trunc", "round"]);
            format!("({a}).{function}()")
        }
        7 => {
            let b = number(rng, width, depth - 1);
            let function = one_of(rng, &["min", "max"]);
            format!("({a}).{function}({b})")
        }
        8 => {
            let (b, condition) = (number(rng, width, depth - 1), condition(rng, depth - 1));
            format!("(if {condition} {{ {a} }} else {{ {b} }})")
        }
        9 => from_the_other(rng, width, depth - 1),
        10 => format!("same({a}, {})", condition(rng, 0)),
        _ => special(rng, width, &a, depth - 1),
    }
}

fn from_the_other(rng: &mut Random, width: Width, depth: u32) -> String {
    match (width, rng.below(3)) {
        (Width::Wide, 0) => "i0.to_f64()".to_owned(),
        (Width::Narrow, 0) => "i0.to_f32()".to_owned(),
        (Width::Wide, _) => format!("({}).to_f64()", number(rng, Width::Narrow, depth)),
        (Width::Narrow, _) => format!("({}).to_f32()", number(rng, Width::Wide, depth)),
    }
}

/// What only one of the types has a function for.
fn special(rng: &mut Random, width: Width, a: &str, depth: u32) -> String {
    match (width, rng.below(4)) {
        (Width::Wide, 0) => format!("f64.from_bits(({a}).to_bits())"),
        (Width::Wide, 1) => format!("deep({a}, {}, 3)", number(rng, Width::Narrow, depth)),
        (Width::Wide, 2) => format!("area(Round({a}))"),
        (Width::Wide, _) => format!("area(Box({}, {a}))", number(rng, Width::Narrow, depth)),
        (Width::Narrow, 0 | 1) => format!("f32.from_bits(({a}).to_bits())"),
        (Width::Narrow, _) => format!("sum_narrow([{a}, n0, n1])"),
    }
}

/// An expression that is true or false.
pub(super) fn condition(rng: &mut Random, depth: u32) -> String {
    let width = any_width(rng);
    let a = number(rng, width, depth);
    match rng.below(8) {
        0..=4 => {
            let b = number(rng, width, depth);
            let operator = one_of(rng, &["<", "<=", ">", ">=", "==", "!="]);
            format!("({a} {operator} {b})")
        }
        5 => format!("({a}).is_nan()"),
        6 => format!("({a}).is_finite()"),
        _ => {
            let b = number(rng, width, 0);
            let operator = one_of(rng, &["&&", "||"]);
            format!("(!({a} < {b}) {operator} i0 % 2 == 0)")
        }
    }
}

/// One of the two types.
pub(super) fn any_width(rng: &mut Random) -> Width {
    if rng.below(2) == 0 {
        Width::Wide
    } else {
        Width::Narrow
    }
}

/// A variable of a type.
pub(super) fn variable(rng: &mut Random, width: Width) -> &'static str {
    match width {
        Width::Wide => one_of(rng, &["w0", "w1"]),
        Width::Narrow => one_of(rng, &["n0", "n1"]),
    }
}
