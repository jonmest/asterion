//! A `Command` of `std/system/processes` as Rust values.

use std::io::{self, PipeReader, PipeWriter};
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
    pub(super) input: Source,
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
    /// How many bytes of each output are kept.
    pub(super) most: u64,
    pub(super) within: Option<Duration>,
}

/// Where the input of a program comes from.
pub(super) enum Source {
    /// This program writes it.
    Written,
    /// What this program reads itself.
    Terminal,
    /// The program before it.
    Program(PipeReader),
}

/// Where an output of a program goes.
pub(super) enum Destination {
    Kept,
    Shown,
    Dropped,
    /// To the program after it, or to where the errors of several programs come together.
    Program(PipeWriter),
}

/// Reads the programs of a `Command`, whose outputs lead to the next one each, and what is said about
/// all of them.
pub(super) fn read(command: u64) -> io::Result<(Vec<Command>, Use)> {
    let field = |position| objects::field(command, position);
    let mut programs: Vec<Command> = elements(field(10)).map(read_one).collect();
    programs.push(read_one(command));
    let mut before: Option<PipeReader> = None;
    let last = programs.len().saturating_sub(1);
    for (position, program) in programs.iter_mut().enumerate() {
        if let Some(before) = before.take() {
            program.input = Source::Program(before);
        }
        if position < last {
            let (reader, writer) = io::pipe()?;
            program.output = Destination::Program(writer);
            before = Some(reader);
        }
    }
    let first = elements(field(10)).next().unwrap_or(command);
    let input = objects::field(first, 5);
    let rest = Use {
        input: if tag(input) == 1 {
            bytes::to_vec(objects::field(input, 0))
        } else {
            Vec::new()
        },
        most: field(8),
        within: some_number(field(9)).map(Duration::from_micros),
    };
    Ok((programs, rest))
}

fn read_one(command: u64) -> Command {
    let field = |position| objects::field(command, position);
    Command {
        program: text::string(field(0)),
        arguments: elements(field(1)).map(text::string).collect(),
        folder: some_object(field(2)).map(text::string),
        variables: elements(field(3))
            .map(|pair| {
                let part = |position| text::string(objects::field(pair, position));
                Variable {
                    name: part(0),
                    value: part(1),
                }
            })
            .collect(),
        adds_variables: field(4) == 0,
        input: if tag(field(5)) == 2 {
            Source::Terminal
        } else {
            Source::Written
        },
        output: destination(field(6)),
        errors: destination(field(7)),
    }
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

/// The object in an `Option` of an object.
fn some_object(option: u64) -> Option<u64> {
    (option != 0).then_some(option)
}

/// The value in an `Option` of a number.
fn some_number(option: u64) -> Option<u64> {
    (tag(option) == 0).then(|| objects::field(option, 0))
}

/// Which variant a value is.
pub(super) fn tag(variant: u64) -> u16 {
    Shape::from_word(memory::read(variant, SHAPE)).map_or(0, |shape| shape.tag)
}
