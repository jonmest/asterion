//! Random programs about loops that hand their elements on in arrays, as `a.map(f).filter(g).sum()` does (decision
//! 0124).
//!
//! The closures of a chain calculate, and some of them panic for some elements, change a variable, write something,
//! perform an operation, or fail. The chains end early or late, stand in the closures of others, and some of their
//! arrays are used once more. A program ends with its first panic, so it has only a few chains.

mod chain;
mod closures;

use std::fmt::Write as _;

use super::numbers::Random;
use chain::Chains;

const DECLARATIONS: &str = include_str!("declarations.txt");

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0xc4a1);
    let functions = 1 + rng.below(3);
    let mut text = DECLARATIONS.to_owned();
    let mut calls = String::new();
    for number in 0..functions {
        let mut chains = Chains::new(&mut rng);
        for _ in 0..2 + chains.rng.below(3) {
            chains.step();
        }
        let body = chains.text;
        write!(
            text,
            "\nfn work{number}(a: Array[i64], b: Array[i64]) -> i64 does Console, Note, Fail[String] {{\n  \
             let mut seen: i64 = 0\n  let mut other: i64 = 1\n{body}  seen + other\n}}\n"
        )
        .ok();
        let [a, b] = [array(&mut rng), array(&mut rng)];
        let clause = pick(
            &mut rng,
            &[
                "resume(n + 1)",
                "resume(n)",
                "if n == 3 { n } else { resume(n * 2) }",
            ],
        );
        write!(
            calls,
            "  let done{number}: Result[i64, String] = attempt {{\n    \
             handle work{number}({a}, {b})? {{ Note.note(n) => {{ print_line(\"note ${{n}}\"); {clause} }} }}\n  }}\n  \
             print_line(done{number}.debug())\n"
        )
        .ok();
    }
    write!(text, "\nfn main() -> Unit does Console {{\n{calls}}}\n").ok();
    text
}

/// A few numbers, of which some are so large that a calculation with them does not fit.
fn array(rng: &mut Random) -> String {
    let length = rng.below(7);
    let numbers: Vec<String> = (0..length)
        .map(|_| match rng.below(14) {
            0 => "9223372036854775000".to_owned(),
            1 => "-9223372036854775000".to_owned(),
            _ => rng.range(-3, 12).to_string(),
        })
        .collect();
    format!("[{}]", numbers.join(", "))
}

/// One of several.
fn pick<T: Copy + Default>(rng: &mut Random, all: &[T]) -> T {
    let count = u64::try_from(all.len()).unwrap_or(0);
    let position = usize::try_from(rng.below(count)).unwrap_or(0);
    all.get(position).copied().unwrap_or_default()
}
