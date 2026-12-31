//! Random programs about what functions give back.
//!
//! Their functions give back records, tuples, `Option`, `Result`, and variants with fields, made in different ways: new,
//! as a constant, from another function, from themselves, or kept from before. The callers open the result, keep it,
//! give it on, or do all of that. Some functions can fail, are left early, or are called through a closure as well.

mod chains;
mod functions;
mod kinds;

use std::fmt::Write as _;

use super::numbers::Random;
use functions::Functions;

/// The types and functions that every program has.
const HELPERS: &str = include_str!("helpers.txt");

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0x9e55);
    let count = 3 + usize::try_from(rng.below(5)).unwrap_or(0);
    let mut functions = Functions::new(&mut rng, count);
    let mut text = HELPERS.to_owned();
    for at in 0..count {
        functions.write(at, &mut text);
    }
    let chain = chains::write(functions.random(), &mut text);
    text.push_str("\nfn main() -> Unit does Console {\n");
    text.push_str(&chain);
    for at in 0..count {
        for (depth, number) in [(0, 3), (1, 4), (3, 7), (4, 10)] {
            let shown = functions.shown(at, &format!("{depth}, {number}, \"m{number}\""));
            writeln!(text, "  print_line(\"f{at} {depth}: ${{{shown}}}\")").ok();
        }
    }
    text.push_str("}\n");
    text
}
