//! A `Command` of `std/process` as Rust values.

use std::time::Duration;

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::{arrays, bytes, text};

/// What to start, and with what.
pub(super) struct Command {
    pub(super) program: String,
    pub(super) arguments: Vec<String>,
    pub(super) folder: Option<String>,
    pub(super) variables: Vec<Variable>,
    /// Whether the program also gets the variables of this one.
    pub(super) adds_variables: bool,
    pub(super) output: Destination,
    pub(super) errors: Destination,
}

/// An environment variable.
pub(super) struct Variable {
    pub(super) name: String,
    pub(super) value: String,
}

/// What a `Command` says about the time after the start.
pub(super) struct Use {
    pub(super) input: Vec<u8>,
    /// How many bytes of each output `run` keeps.
    pub(super) most: u64,
    pub(super) within: Option<Duration>,
}

/// Where an output goes: the variants of `Destination`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Destination {
    Kept,
    Shown,
    Dropped,
}

/// Reads a `Command`.
pub(super) fn read(command: u64) -> (Command, Use) {
    let field = |position| objects::field(command, position);
    let variables = field(3);
    let start = Command {
        program: text::string(field(0)),
        arguments: elements(field(1)).map(text::string).collect(),
        folder: some(field(2)).map(text::string),
        variables: elements(objects::field(variables, 0))
            .map(|pair| {
                let part = |position| text::string(objects::field(pair, position));
                Variable {
                    name: part(0),
                    value: part(1),
                }
            })
            .collect(),
        adds_variables: tag(variables) == 0,
        output: destination(field(5)),
        errors: destination(field(6)),
    };
    let rest = Use {
        input: bytes::to_vec(field(4)),
        most: field(7),
        within: some(field(8)).map(Duration::from_millis),
    };
    (start, rest)
}

fn destination(destination: u64) -> Destination {
    match tag(destination) {
        1 => Destination::Shown,
        2 => Destination::Dropped,
        _ => Destination::Kept,
    }
}

fn elements(array: u64) -> impl Iterator<Item = u64> {
    (0..arrays::length(array)).map(move |position| arrays::element(array, position))
}

/// The value in an `Option`.
fn some(option: u64) -> Option<u64> {
    (tag(option) == 0).then(|| objects::field(option, 0))
}

/// Which variant a value is.
pub(super) fn tag(variant: u64) -> u16 {
    Shape::from_word(memory::read(variant, SHAPE)).map_or(0, |shape| shape.tag)
}
