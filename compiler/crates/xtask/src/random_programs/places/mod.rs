//! Random programs about steps that change something inside of a variable (EXP-07).
//!
//! `rows[i].items = rows[i].items.push(x)`, `grid[i][j] = x`, and steps on a state in a record change what is there in
//! place, if nobody can tell. So these programs try to tell: somebody else has the old value, the position is another
//! one after a part of the step, a closure or a clause changes the same place in the middle, and a step fails or stops
//! before its end. A program writes every variable after each block of steps.
//!
//! Others go on from the same old array, which lives on, and from parts of arrays and parts of those, also in maps and
//! records. Arrays may share elements (decision 0121), and nobody may see what somebody else added or wrote.
//!
//! No step makes an array shorter than the positions that the programs use, so a panic is a mistake of the compiler.

mod blocks;
mod steps;

use super::numbers::Random;
use blocks::Blocks;

/// The types and functions that all programs have.
const DECLARATIONS: &str = include_str!("declarations.txt");

/// Writes a program for `seed`.
pub(crate) fn generate(seed: u64) -> String {
    let mut rng = Random::new(seed ^ 0x3c3c);
    let mut blocks = Blocks::new(&mut rng);
    blocks.write();
    DECLARATIONS.replace("BLOCKS", &blocks.text)
}
