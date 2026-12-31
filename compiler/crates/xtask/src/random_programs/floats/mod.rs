//! Random programs that calculate with `f64` and `f32` (TYP-47).
//!
//! The numbers are often `NaN`, infinite, or `-0.0`. They go through variables, loops, records, arrays, closures, clauses,
//! and the values of stops, between numbers of other types. A program writes the bits of all its variables after each step.

mod numbers;
mod steps;

use std::fmt::Write as _;

use super::numbers::Random;
use numbers::Width;

/// The functions and types that every program has.
const HELPERS: &str = include_str!("helpers.txt");

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0xf10a);
    let mut text = HELPERS.to_owned();
    let mut body = String::new();
    let count = 4 + rng.below(6);
    for _ in 0..count {
        steps::step(&mut rng, &mut body, 2);
        body.push_str("  show(w0, w1, n0, n1, i0, pair)\n");
    }
    let [w0, w1] = [(); 2].map(|()| numbers::literal(&mut rng, Width::Wide));
    let [n0, n1] = [(); 2].map(|()| numbers::literal(&mut rng, Width::Narrow));
    write!(
        text,
        "
fn show(w0: f64, w1: f64, n0: f32, n1: f32, i0: i64, pair: Pair) -> Unit does Console {{
  print_line(\"${{wide_text(w0)}}, ${{wide_text(w1)}}, ${{narrow_text(n0)}}, ${{narrow_text(n1)}}, ${{i0}}\")
  print_line(\"  ${{wide_text(pair.wide)}}, ${{narrow_text(pair.narrow)}}, ${{pair.count}}\")
}}

fn work(start_wide: f64, start_narrow: f32) -> Unit does Console {{
  let mut w0 = start_wide
  let mut w1 = {w1}
  let mut n0 = start_narrow
  let mut n1 = {n1}
  let mut i0: i64 = 3
  let mut pair = Pair {{ wide: w1, narrow: n0, count: 1 }}
  let mut ws = [w0, w1, 0.1]
  let mut ns = [n0, n1, 0.1f32]
{body}  print_line(\"${{wide_text(largest(ws))}}, ${{narrow_text(sum_narrow(ns))}}\")
}}

fn main() -> Unit does Console {{
  work({w0}, {n0})
  work(0.1, 0.1f32)
}}
"
    )
    .ok();
    text
}
