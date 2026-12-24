//! What went wrong with a program: the variants of `ProcessProblem`.

use std::io::{self, ErrorKind};
use std::path::Path;
use std::time::Duration;

use asterion_runtime_values::{text, values};

use super::command::Command;
use crate::results;

/// A variant of `ProcessProblem` that the runtime library gives. `Failed` is the library's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Problem {
    NotFound,
    NotAllowed,
    NoFolder(String),
    TooMuchOutput(u64),
    TookTooLong(Duration),
    InputEnded,
    NotText,
    /// Another problem, with the message of the system.
    Other(String),
}

impl Problem {
    /// `Err` of a `ProcessError` with the program and this problem.
    pub(super) fn failure(&self, program: &str) -> u64 {
        results::err(results::error(program, self.object()))
    }

    fn object(&self) -> u64 {
        match self {
            Problem::NotFound => results::problem(0, None),
            Problem::NotAllowed => results::problem(1, None),
            Problem::NoFolder(folder) => values::fields(2, &[text::new(folder)], 1),
            Problem::TooMuchOutput(most) => values::fields(4, &[*most], 0),
            Problem::TookTooLong(limit) => {
                let micros = u64::try_from(limit.as_micros()).unwrap_or(u64::MAX);
                values::fields(5, &[micros], 0)
            }
            Problem::InputEnded => results::problem(6, None),
            Problem::NotText => results::problem(7, None),
            Problem::Other(message) => results::problem(8, Some(message)),
        }
    }
}

/// The problem of an error of starting a program. The system gives the same errors for a folder
/// that is not there as for the program.
pub(super) fn of_start(error: &io::Error, command: &Command) -> Problem {
    if let Some(folder) = &command.folder
        && !Path::new(folder).is_dir()
    {
        return Problem::NoFolder(folder.clone());
    }
    if error.kind() == ErrorKind::NotFound {
        Problem::NotFound
    } else if error.kind() == ErrorKind::PermissionDenied {
        Problem::NotAllowed
    } else {
        Problem::Other(error.to_string())
    }
}
