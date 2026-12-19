//! Scalar expressions of the random programs.

use super::numbers::Random;

/// A kind of value that a random program can make.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scalar {
    I32,
    I64,
    F64,
    Bool,
    String,
}

impl Scalar {
    /// A kind chosen at random.
    pub(crate) fn random(rng: &mut Random) -> Self {
        match rng.below(5) {
            0 => Self::I32,
            1 => Self::I64,
            2 => Self::F64,
            3 => Self::Bool,
            _ => Self::String,
        }
    }

    /// Its name in Asterion.
    pub(crate) fn ty(self) -> &'static str {
        match self {
            Self::I32 => "i32",
            Self::I64 => "i64",
            Self::F64 => "f64",
            Self::Bool => "Bool",
            Self::String => "String",
        }
    }

    /// An expression of this kind.
    pub(crate) fn expr(self, rng: &mut Random, depth: u32, names: &Names) -> String {
        match self {
            Self::I32 => i32_expr(rng, depth, names),
            Self::I64 => i64_expr(rng, depth, names),
            Self::F64 => f64_expr(rng, depth, names),
            Self::Bool => bool_expr(rng, depth, names),
            Self::String => string_expr(rng, names),
        }
    }
}

/// A field of a random record.
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) ty: Scalar,
}

/// What a random sum type carries.
pub(crate) struct Choice {
    pub(crate) one: Scalar,
    pub(crate) left: Scalar,
    pub(crate) right: Scalar,
    pub(crate) picked: u64,
}

/// Names of values that later expressions may read.
#[derive(Default)]
pub(crate) struct Names {
    pub(crate) i32: Vec<String>,
    pub(crate) i64: Vec<String>,
    pub(crate) f64: Vec<String>,
    pub(crate) bool: Vec<String>,
    pub(crate) string: Vec<String>,
}

impl Names {
    /// Adds a value of this kind.
    pub(crate) fn add(&mut self, ty: Scalar, name: &str) {
        let list = match ty {
            Scalar::I32 => &mut self.i32,
            Scalar::I64 => &mut self.i64,
            Scalar::F64 => &mut self.f64,
            Scalar::Bool => &mut self.bool,
            Scalar::String => &mut self.string,
        };
        list.push(name.to_owned());
    }
}

fn pick_name(rng: &mut Random, names: &[String]) -> Option<String> {
    if names.is_empty() {
        return None;
    }
    let bound = u64::try_from(names.len()).unwrap_or(1);
    let at = usize::try_from(rng.below(bound)).unwrap_or(0);
    names.get(at).cloned()
}

fn maybe_name(rng: &mut Random, names: &[String]) -> Option<String> {
    if !names.is_empty() && rng.below(10) < 3 {
        pick_name(rng, names)
    } else {
        None
    }
}

fn any_name(rng: &mut Random, names: &Names) -> Option<String> {
    match rng.below(5) {
        0 => pick_name(rng, &names.i32),
        1 => pick_name(rng, &names.i64),
        2 => pick_name(rng, &names.f64),
        3 => pick_name(rng, &names.bool),
        _ => pick_name(rng, &names.string),
    }
}

fn i32_leaf(rng: &mut Random, names: &Names) -> String {
    if let Some(name) = maybe_name(rng, &names.i32) {
        return name;
    }
    format!("{}", rng.range(-4, 4))
}

pub(crate) fn i32_expr(rng: &mut Random, depth: u32, names: &Names) -> String {
    if depth == 0 || rng.below(5) == 0 {
        return i32_leaf(rng, names);
    }
    let left = i32_expr(rng, depth - 1, names);
    match rng.below(10) {
        0 => {
            let right = i32_expr(rng, depth - 1, names);
            format!("({left} + {right})")
        }
        1 => {
            let right = i32_expr(rng, depth - 1, names);
            format!("({left} - {right})")
        }
        2 => {
            let factor = rng.range(-3, 3);
            format!("({left} * {factor})")
        }
        3 => format!("(-{left})"),
        4 => {
            let divisor = rng.range(1, 5);
            format!("({left} / {divisor})")
        }
        5 => {
            let divisor = rng.range(1, 5);
            format!("({left} % {divisor})")
        }
        _ => i32_leaf(rng, names),
    }
}

fn i64_leaf(rng: &mut Random, names: &Names) -> String {
    if let Some(name) = maybe_name(rng, &names.i64) {
        return name;
    }
    format!("{}", rng.range(-4, 4))
}

pub(crate) fn i64_expr(rng: &mut Random, depth: u32, names: &Names) -> String {
    if depth == 0 || rng.below(5) == 0 {
        return i64_leaf(rng, names);
    }
    let left = i64_expr(rng, depth - 1, names);
    match rng.below(10) {
        0 => {
            let right = i64_expr(rng, depth - 1, names);
            format!("({left} + {right})")
        }
        1 => {
            let right = i64_expr(rng, depth - 1, names);
            format!("({left} - {right})")
        }
        2 => {
            let factor = rng.range(-3, 3);
            format!("({left} * {factor})")
        }
        3 => format!("(-{left})"),
        4 => {
            let divisor = rng.range(1, 5);
            format!("({left} / {divisor})")
        }
        5 => {
            let divisor = rng.range(1, 5);
            format!("({left} % {divisor})")
        }
        _ => i64_leaf(rng, names),
    }
}

fn f64_literal(rng: &mut Random) -> &'static str {
    match rng.below(9) {
        0 => "-3.5",
        1 => "-1.5",
        2 => "-0.5",
        3 => "0.0",
        4 => "0.25",
        5 => "0.5",
        6 => "1.0",
        7 => "1.5",
        _ => "3.5",
    }
}

fn f64_leaf(rng: &mut Random, names: &Names) -> String {
    if let Some(name) = maybe_name(rng, &names.f64) {
        return name;
    }
    f64_literal(rng).to_owned()
}

pub(crate) fn f64_expr(rng: &mut Random, depth: u32, names: &Names) -> String {
    if depth == 0 || rng.below(5) == 0 {
        return f64_leaf(rng, names);
    }
    let left = f64_expr(rng, depth - 1, names);
    match rng.below(8) {
        0 => {
            let right = f64_expr(rng, depth - 1, names);
            format!("({left} + {right})")
        }
        1 => {
            let right = f64_expr(rng, depth - 1, names);
            format!("({left} - {right})")
        }
        2 => {
            let factor = match rng.below(5) {
                0 => "-2.0",
                1 => "-0.5",
                2 => "0.5",
                3 => "1.5",
                _ => "2.0",
            };
            format!("({left} * {factor})")
        }
        3 => format!("(-{left})"),
        4 => {
            let divisor = match rng.below(3) {
                0 => "2.0",
                1 => "4.0",
                _ => "8.0",
            };
            format!("({left} / {divisor})")
        }
        _ => f64_leaf(rng, names),
    }
}

fn compare_op(rng: &mut Random) -> &'static str {
    match rng.below(6) {
        0 => "==",
        1 => "!=",
        2 => "<",
        3 => "<=",
        4 => ">",
        _ => ">=",
    }
}

fn comparison(rng: &mut Random, left: &str, right: &str) -> String {
    let op = compare_op(rng);
    format!("({left} {op} {right})")
}

pub(crate) fn bool_expr(rng: &mut Random, depth: u32, names: &Names) -> String {
    if depth == 0 || rng.below(5) == 0 {
        if let Some(name) = maybe_name(rng, &names.bool) {
            return name;
        }
        return if rng.below(3) == 0 { "false" } else { "true" }.to_owned();
    }
    match rng.below(7) {
        0 => {
            let left = i32_expr(rng, 0, names);
            let right = i32_expr(rng, 0, names);
            comparison(rng, &left, &right)
        }
        1 => {
            let left = i64_expr(rng, 0, names);
            let right = i64_expr(rng, 0, names);
            comparison(rng, &left, &right)
        }
        2 => {
            let left = f64_expr(rng, 0, names);
            let right = f64_expr(rng, 0, names);
            comparison(rng, &left, &right)
        }
        3 => {
            let left = bool_expr(rng, depth - 1, names);
            let right = bool_expr(rng, depth - 1, names);
            let op = if rng.below(2) == 0 { "==" } else { "!=" };
            format!("({left} {op} {right})")
        }
        4 => {
            let value = bool_expr(rng, depth - 1, names);
            format!("(!{value})")
        }
        5 => {
            let left = bool_expr(rng, depth - 1, names);
            let right = bool_expr(rng, depth - 1, names);
            format!("({left} && {right})")
        }
        _ => {
            let left = bool_expr(rng, depth - 1, names);
            let right = bool_expr(rng, depth - 1, names);
            format!("({left} || {right})")
        }
    }
}

pub(crate) fn word(rng: &mut Random) -> &'static str {
    match rng.below(8) {
        0 => "alpha",
        1 => "beta",
        2 => "gamma",
        3 => "delta",
        4 => "omega",
        5 => "tea",
        6 => "pear",
        _ => "red",
    }
}

fn template_value(rng: &mut Random, names: &Names) -> String {
    match rng.below(6) {
        0 | 1 => format!("{}", rng.range(-4, 4)),
        2 => f64_literal(rng).to_owned(),
        3 => if rng.below(2) == 0 { "true" } else { "false" }.to_owned(),
        4 => format!("\"{}\"", word(rng)),
        _ => any_name(rng, names).unwrap_or_else(|| format!("{}", rng.range(-4, 4))),
    }
}

pub(crate) fn string_expr(rng: &mut Random, names: &Names) -> String {
    if rng.below(4) == 0 {
        return format!("\"{}\"", word(rng));
    }
    let first = word(rng);
    let second = word(rng);
    let left = template_value(rng, names);
    let right = template_value(rng, names);
    format!("\"{first} ${{{left}}} {second} ${{{right}}}\"")
}
