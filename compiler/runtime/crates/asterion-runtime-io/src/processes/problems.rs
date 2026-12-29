//! What went wrong with a program: the variants of `ProcessProblem`.

use std::ffi::OsStr;
use std::io::{self, ErrorKind};
use std::path::Path;
use std::time::Duration;

use asterion_runtime_values::{text, values};

use crate::results;

/// A variant of `ProcessProblem` that the runtime library gives. `Failed` and
/// `NotText` are the library's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Problem {
    NotFound,
    NotAllowed,
    NoFolder(String),
    TooMuchOutput(u64),
    TimedOut(Duration),
    InputEnded,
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
            Problem::TimedOut(limit) => {
                let micros = u64::try_from(limit.as_micros()).unwrap_or(u64::MAX);
                values::fields(5, &[micros], 0)
            }
            Problem::InputEnded => results::problem(6, None),
            Problem::Other(message) => results::problem(8, Some(message)),
        }
    }
}

/// The problem of an error of starting a program. The system gives the same errors for a folder
/// that is not there as for the program.
pub(super) fn of_start(error: &io::Error, folder: Option<&OsStr>) -> Problem {
    if let Some(folder) = folder
        && !Path::new(folder).is_dir()
    {
        return Problem::NoFolder(folder.to_string_lossy().into_owned());
    }
    if error.kind() == ErrorKind::NotFound {
        Problem::NotFound
    } else if error.kind() == ErrorKind::PermissionDenied {
        Problem::NotAllowed
    } else {
        Problem::Other(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use asterion_abi::is_variant;
    use asterion_runtime_values::values;

    use super::Problem;

    // [PRG-60]
    #[test]
    fn a_problem_has_the_number_of_its_variant_in_the_library() {
        for problem in [
            Problem::NotFound,
            Problem::NotAllowed,
            Problem::NoFolder(String::new()),
            Problem::TooMuchOutput(0),
            Problem::TimedOut(Duration::ZERO),
            Problem::InputEnded,
            Problem::Other(String::new()),
        ] {
            let number = values::tag(problem.object());
            let name = format!("{problem:?}");
            assert!(
                is_variant("system/processes/problem ProcessProblem", number, &name),
                "{name}"
            );
        }
    }
}
