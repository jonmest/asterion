//! A `Command` of `std/system/processes` as Rust values.

use std::ffi::{OsStr, OsString};
use std::io::{self, PipeReader, PipeWriter};
use std::os::unix::ffi::OsStrExt;
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_values::{arrays, bytes, text, values};

use super::problems::Problem;
use crate::files;

/// What to start, and with what.
pub(super) struct Command {
    pub(super) program: Word,
    pub(super) arguments: Vec<Word>,
    pub(super) folder: Option<Word>,
    pub(super) variables: Vec<Variable>,
    /// Whether the program also gets the variables of this one.
    pub(super) adds_variables: bool,
    pub(super) input: Source,
    pub(super) output: Destination,
    pub(super) errors: Destination,
}

/// An environment variable.
pub(super) struct Variable {
    pub(super) name: Word,
    pub(super) value: Word,
}

/// A text as the system can get it, or the text that it cannot get.
pub(super) enum Word {
    Os(OsString),
    Bad(String),
}

impl Word {
    /// The text of an Asterion text, converted once.
    pub(super) fn read(text: u64) -> Word {
        let written = text::as_str(text);
        match files::bytes_of_text(written) {
            Some(os) => Word::Os(os),
            None => Word::Bad(written.to_owned()),
        }
    }

    /// The bytes for the system, or the problem for a text that has none.
    pub(super) fn os(&self, what: &str) -> Result<&OsStr, Problem> {
        match self {
            Word::Os(os) => Ok(os),
            Word::Bad(_) => {
                let message = format!("{what} cannot have a zero character");
                Err(Problem::Other(message))
            }
        }
    }

    /// The text as the program wrote it.
    pub(super) fn written(&self) -> String {
        match self {
            Word::Os(os) => files::text_of_bytes(os),
            Word::Bad(text) => text.clone(),
        }
    }

    /// Whether this is the name of no variable: empty, or with `=` in it.
    pub(super) fn cannot_name(&self) -> bool {
        match self {
            Word::Os(name) => {
                let bytes = name.as_bytes();
                bytes.is_empty() || bytes.contains(&b'=')
            }
            Word::Bad(_) => false,
        }
    }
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
        program: Word::read(field(0)),
        arguments: elements(field(1)).map(Word::read).collect(),
        folder: some_object(field(2)).map(Word::read),
        variables: elements(field(3))
            .map(|pair| {
                let part = |position| Word::read(objects::field(pair, position));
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
    values::object_in(option)
}

/// The value in an `Option` of a number.
fn some_number(option: u64) -> Option<u64> {
    (tag(option) == 0).then(|| objects::field(option, 0))
}

/// Which variant a value is.
pub(super) fn tag(variant: u64) -> u16 {
    objects::tag_of(variant)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    use asterion_runtime_objects::objects;
    use asterion_runtime_values::text;

    use super::Word;

    // [PRG-60]
    #[test]
    fn a_word_is_converted_once_and_keeps_the_text_that_it_came_from() {
        let escaped = text::new("r\0e9");
        let word = Word::read(escaped);
        objects::release(escaped);
        assert_eq!(word.os("a program").unwrap().as_bytes(), b"r\xe9");
        assert_eq!(word.written(), "r\0e9");
        assert!(!word.cannot_name());
        let zero = text::new("a\0b");
        let bad = Word::read(zero);
        objects::release(zero);
        let error = bad.os("an argument").err().unwrap();
        assert!(matches!(
            error,
            super::Problem::Other(message) if message == "an argument cannot have a zero character"
        ));
        assert_eq!(bad.written(), "a\0b");
        let equals_text = text::new("A=B");
        let equals = Word::read(equals_text);
        objects::release(equals_text);
        assert!(equals.cannot_name());
        assert_eq!(equals.os("a variable").unwrap(), OsStr::new("A=B"));
        let empty_text = text::new("");
        let empty = Word::read(empty_text);
        objects::release(empty_text);
        assert!(empty.cannot_name());
    }
}
