//! Scalar expressions of the random programs.

use super::expr::Env;
use super::numbers::{self, Random};
use super::types::Type;

fn i32_leaf(rng: &mut Random, env: &Env) -> String {
    if let Some(name) = env.maybe_pick(rng, &Type::I32) {
        return name;
    }
    format!("{}", rng.range(-4, 4))
}

/// A small `i32` expression with no overflow or division by zero.
pub(crate) fn i32_expr(rng: &mut Random, depth: u32, env: &Env) -> String {
    if depth == 0 || rng.below(6) == 0 {
        return i32_leaf(rng, env);
    }
    let left = i32_expr(rng, depth - 1, env);
    match rng.below(9) {
        0 => {
            let right = i32_expr(rng, depth - 1, env);
            format!("({left} + {right})")
        }
        1 => {
            let right = i32_expr(rng, depth - 1, env);
            format!("({left} - {right})")
        }
        2 => format!("({left} * {})", rng.range(-3, 3)),
        3 => format!("(-({left}))"),
        4 => format!("({left} / {})", rng.range(1, 4)),
        5 => format!("({left} % {})", rng.range(1, 4)),
        6 => {
            let right = i32_expr(rng, depth - 1, env);
            format!("({left} * {right} % {})", rng.range(1, 4))
        }
        _ => i32_leaf(rng, env),
    }
}

fn i64_leaf(rng: &mut Random, env: &Env) -> String {
    if let Some(name) = env.maybe_pick(rng, &Type::I64) {
        return name;
    }
    format!("{}", rng.range(-4, 4))
}

/// A small `i64` expression with no overflow or division by zero.
pub(crate) fn i64_expr(rng: &mut Random, depth: u32, env: &Env) -> String {
    if depth == 0 || rng.below(6) == 0 {
        return i64_leaf(rng, env);
    }
    let left = i64_expr(rng, depth - 1, env);
    match rng.below(9) {
        0 => {
            let right = i64_expr(rng, depth - 1, env);
            format!("({left} + {right})")
        }
        1 => {
            let right = i64_expr(rng, depth - 1, env);
            format!("({left} - {right})")
        }
        2 => format!("({left} * {})", rng.range(-3, 3)),
        3 => format!("(-({left}))"),
        4 => format!("({left} / {})", rng.range(1, 4)),
        5 => format!("({left} % {})", rng.range(1, 4)),
        6 => {
            let right = i64_expr(rng, depth - 1, env);
            format!("({left} * {right} % {})", rng.range(1, 4))
        }
        _ => i64_leaf(rng, env),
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

fn f64_leaf(rng: &mut Random, env: &Env) -> String {
    if let Some(name) = env.maybe_pick(rng, &Type::F64) {
        return name;
    }
    f64_literal(rng).to_owned()
}

/// A small `f64` expression that never divides by zero.
pub(crate) fn f64_expr(rng: &mut Random, depth: u32, env: &Env) -> String {
    if depth == 0 || rng.below(6) == 0 {
        return f64_leaf(rng, env);
    }
    let left = f64_expr(rng, depth - 1, env);
    match rng.below(8) {
        0 => {
            let right = f64_expr(rng, depth - 1, env);
            format!("({left} + {right})")
        }
        1 => {
            let right = f64_expr(rng, depth - 1, env);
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
        3 => format!("(-({left}))"),
        4 => {
            let divisor = match rng.below(3) {
                0 => "2.0",
                1 => "4.0",
                _ => "8.0",
            };
            format!("({left} / {divisor})")
        }
        _ => f64_leaf(rng, env),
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

/// A `Bool` expression built from comparisons and Boolean operators.
pub(crate) fn bool_expr(rng: &mut Random, depth: u32, env: &Env) -> String {
    if depth == 0 || rng.below(6) == 0 {
        if let Some(name) = env.maybe_pick(rng, &Type::Bool) {
            return name;
        }
        return if rng.below(3) == 0 { "false" } else { "true" }.to_owned();
    }
    match rng.below(9) {
        0 => {
            let left = i32_expr(rng, 0, env);
            let right = i32_expr(rng, 0, env);
            comparison(rng, &left, &right)
        }
        1 => {
            let left = i64_expr(rng, 0, env);
            let right = i64_expr(rng, 0, env);
            comparison(rng, &left, &right)
        }
        2 => {
            let left = f64_expr(rng, 0, env);
            let right = f64_expr(rng, 0, env);
            comparison(rng, &left, &right)
        }
        3 => {
            let left = string_expr(rng, env);
            let right = string_expr(rng, env);
            let op = if rng.below(2) == 0 { "==" } else { "!=" };
            format!("({left} {op} {right})")
        }
        4 => {
            let left = bool_expr(rng, depth - 1, env);
            let right = bool_expr(rng, depth - 1, env);
            let op = if rng.below(2) == 0 { "==" } else { "!=" };
            format!("({left} {op} {right})")
        }
        5 => format!("(!({}))", bool_expr(rng, depth - 1, env)),
        6 => {
            let left = bool_expr(rng, depth - 1, env);
            let right = bool_expr(rng, depth - 1, env);
            format!("({left} && {right})")
        }
        7 => {
            let left = bool_expr(rng, depth - 1, env);
            let right = bool_expr(rng, depth - 1, env);
            format!("({left} || {right})")
        }
        _ => {
            let left = i32_expr(rng, 0, env);
            let right = i32_expr(rng, 0, env);
            let op = if rng.below(2) == 0 { "==" } else { "!=" };
            format!("({left} {op} {right})")
        }
    }
}

fn display_piece(rng: &mut Random, env: &Env) -> String {
    match rng.below(8) {
        0 => format!("{}", rng.range(-4, 4)),
        1 => f64_literal(rng).to_owned(),
        2 => if rng.below(2) == 0 { "true" } else { "false" }.to_owned(),
        3 => format!("\"{}\"", numbers::text_word(rng)),
        4 => env
            .pick(rng, &Type::I32)
            .unwrap_or_else(|| format!("{}", rng.range(-4, 4))),
        5 => env
            .pick(rng, &Type::String)
            .unwrap_or_else(|| format!("\"{}\"", numbers::text_word(rng))),
        6 => env
            .pick(rng, &Type::Bool)
            .unwrap_or_else(|| "true".to_owned()),
        _ => env
            .pick(rng, &Type::I64)
            .unwrap_or_else(|| format!("{}", rng.range(-4, 4))),
    }
}

/// A text expression with `${...}` parts.
pub(crate) fn string_expr(rng: &mut Random, env: &Env) -> String {
    if rng.below(5) == 0 {
        return format!("\"{}\"", numbers::text_word(rng));
    }
    let first = numbers::text_word(rng);
    let second = numbers::text_word(rng);
    let left = template_value(rng, env);
    let right = template_value(rng, env);
    format!("\"{first} ${{{left}}} {second} ${{{right}}}\"")
}

fn template_value(rng: &mut Random, env: &Env) -> String {
    match rng.below(6) {
        0 => format!("{}", rng.range(-4, 4)),
        1 => f64_literal(rng).to_owned(),
        2 => if rng.below(2) == 0 { "true" } else { "false" }.to_owned(),
        3 => format!("\"{}\"", numbers::text_word(rng)),
        4 => display_piece(rng, env),
        _ => env
            .pick(rng, &Type::String)
            .unwrap_or_else(|| format!("\"{}\"", numbers::text_word(rng))),
    }
}

/// A scalar expression of `ty`.
pub(crate) fn scalar_expr(rng: &mut Random, ty: Type, depth: u32, env: &Env) -> String {
    match ty {
        Type::I32 => i32_expr(rng, depth, env),
        Type::I64 => i64_expr(rng, depth, env),
        Type::F64 => f64_expr(rng, depth, env),
        Type::Bool => bool_expr(rng, depth, env),
        Type::String => string_expr(rng, env),
        Type::Record(_) | Type::Sum(_) => i32_leaf(rng, env),
    }
}
