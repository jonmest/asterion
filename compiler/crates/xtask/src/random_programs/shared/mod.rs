//! Random programs about variables that closures and clauses share (MODE-20).
//!
//! Each step gives a variable to a function that still reads the value while a closure, a clause, or deferred code
//! gives the variable another one, and mostly puts the result back into the same variable. The values are arrays,
//! texts, maps, records, and variants with an array. A program writes every variable after each step.

mod kinds;
mod steps;

use std::fmt::Write as _;

use super::numbers::Random;
use kinds::Kind;
use steps::{Steps, Variable};

/// The names of the variables.
const NAMES: [&str; 3] = ["v0", "v1", "v2"];

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0x5aa5);
    let count = usize::try_from(1 + rng.below(3)).unwrap_or(1);
    let mut variables = NAMES.map(|name| Variable {
        name,
        kind: Kind::any(&mut rng),
    });
    let variables = variables.get_mut(..count).unwrap_or_default();
    let steps = 3 + rng.below(6);
    let mut body = Steps::new(&mut rng, variables);
    for _ in 0..steps {
        body.step();
    }
    let body = body.text;
    let mut text = kinds::declarations();
    // The steps are in a function whose caller still has the first values, and shows them at the end.
    let mut parameters = Vec::new();
    let mut starts = String::new();
    let mut shown = String::new();
    for Variable { name, kind } in variables.iter() {
        parameters.push(format!("start_{name}: {}", kind.type_text()));
        let start = kind.new_value(&mut rng, "0");
        writeln!(starts, "  let start_{name}: {} = {start}", kind.type_text()).ok();
        writeln!(
            shown,
            "  print_line(\"start ${{read_{}(start_{name})}}\")",
            kind.name()
        )
        .ok();
    }
    let arguments: Vec<String> = variables
        .iter()
        .map(|variable| format!("start_{}", variable.name))
        .collect();
    let mut declared = String::new();
    for Variable { name, .. } in variables.iter() {
        writeln!(declared, "  let mut {name} = start_{name}").ok();
    }
    write!(
        text,
        "\nfn work({}) -> Unit does Console {{\n{declared}{body}}}\n\n\
         fn main() -> Unit does Console {{\n{starts}  work({})\n{shown}}}\n",
        parameters.join(", "),
        arguments.join(", "),
    )
    .ok();
    text
}
