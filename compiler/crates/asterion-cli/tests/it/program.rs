//! Runs the program.

use std::process::{Command, Output};

pub(crate) fn asterion(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(arguments)
        .output()
        .unwrap()
}
