//! What went wrong with a file or folder: the variants of `FileProblem`, from the errors of the
//! system (PRG-13).

use std::cell::RefCell;
use std::io;

use asterion_runtime_objects::pair::Pair;
use asterion_runtime_tasks::Asked;
use asterion_runtime_values::{text, values};

use crate::reactor::{self, Work};
use crate::results;

/// A variant of `FileProblem`. Only the library fails with its last one, `Outside`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileProblem {
    NotFound,
    NoFolder,
    NotAllowed,
    WrongMode,
    IsFolder,
    NotFolder,
    Exists,
    NotEmpty,
    NotText,
    NoSpace,
    /// Another problem, in words.
    Other(String),
}

impl FileProblem {
    /// The value of `FileProblem`.
    fn object(&self) -> u64 {
        match self {
            FileProblem::NotFound => results::problem(0, None),
            FileProblem::NoFolder => results::problem(1, None),
            FileProblem::NotAllowed => results::problem(2, None),
            FileProblem::WrongMode => results::problem(3, None),
            FileProblem::IsFolder => results::problem(4, None),
            FileProblem::NotFolder => results::problem(5, None),
            FileProblem::Exists => results::problem(6, None),
            FileProblem::NotEmpty => results::problem(7, None),
            FileProblem::NotText => results::problem(8, None),
            FileProblem::NoSpace => results::problem(9, None),
            FileProblem::Other(message) => results::problem(10, Some(message)),
        }
    }
}

/// A failure: what was tried with which path, as in "cannot `tried` `path`", and why it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failed {
    pub path: String,
    pub tried: String,
    pub problem: FileProblem,
}

impl Failed {
    pub(super) fn new(tried: impl Into<String>, path: &str, problem: FileProblem) -> Failed {
        Failed {
            path: path.to_owned(),
            tried: tried.into(),
            problem,
        }
    }

    /// The failure for an error of the system.
    pub(super) fn of(tried: impl Into<String>, path: &str, error: &io::Error) -> Failed {
        Failed::new(tried, path, of(error))
    }

    /// The failure to make something at `path`: if something was not found, it is the folder.
    pub(super) fn to_make(tried: impl Into<String>, path: &str, error: &io::Error) -> Failed {
        let mut problem = of(error);
        if problem == FileProblem::NotFound && !path.is_empty() {
            problem = FileProblem::NoFolder;
        }
        Failed::new(tried, path, problem)
    }

    /// The value of `FileError`.
    pub(super) fn object(&self) -> u64 {
        let parts = [
            text::new(&self.path),
            text::new(&self.tried),
            self.problem.object(),
        ];
        values::fields(0, &parts, 0b111)
    }
}

/// Makes the answer of an operation.
pub(crate) fn answer<T>(result: Result<T, Failed>, make: impl FnOnce(T) -> u64) -> u64 {
    match result {
        Ok(value) => make(value),
        Err(failed) => results::err(failed.object()),
    }
}

/// Runs work on a thread for work that blocks, and makes the answer of its operation.
pub(crate) fn wait<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failed> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let waited = reactor::wait_blocking(Work::File, work);
    results::answer(waited, |result| answer(result, make))
}

/// The same for work that changes something. A task that is cancelled meanwhile stops after it, so that nothing
/// changes any more when the program goes on: a file that it writes then would be written over later. Long work
/// looks at [`go_on`] between its steps.
pub(crate) fn change<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Failed> + Send + 'static,
    make: impl FnOnce(T) -> u64,
) -> Pair {
    let waited = reactor::change_blocking(Work::File, move |asked| {
        let before = ASKED.replace(Some(asked.clone()));
        let result = work();
        ASKED.set(before);
        result
    });
    results::answer(waited, |result| answer(result, make))
}

thread_local! {
    /// What says whether the task whose work this thread does was cancelled.
    static ASKED: RefCell<Option<Asked>> = const { RefCell::new(None) };
}

/// Fails if the task that waits for the work of [`change`] was cancelled. Nobody sees this failure, because the
/// task stops.
pub(super) fn go_on() -> io::Result<()> {
    if ASKED.with_borrow(|asked| asked.as_ref().is_some_and(Asked::is_now)) {
        return Err(io::Error::from(io::ErrorKind::Interrupted));
    }
    Ok(())
}

/// The problem of an error of the system.
pub(crate) fn of(error: &io::Error) -> FileProblem {
    let Some(number) = error.raw_os_error() else {
        return FileProblem::Other(error.to_string());
    };
    match number {
        // The second one is for `a/b` where `a` is a file.
        libc::ENOENT | libc::ENOTDIR => FileProblem::NotFound,
        libc::EACCES | libc::EPERM => FileProblem::NotAllowed,
        libc::EISDIR => FileProblem::IsFolder,
        libc::EEXIST => FileProblem::Exists,
        libc::ENOTEMPTY => FileProblem::NotEmpty,
        libc::ENOSPC | libc::EDQUOT => FileProblem::NoSpace,
        other => {
            let words = words(other).map_or_else(|| error.to_string(), str::to_owned);
            FileProblem::Other(words)
        }
    }
}

/// Plain words for the errors that a file system gives most.
fn words(number: i32) -> Option<&'static str> {
    let found = match number {
        libc::EROFS => "this disk can only be read",
        libc::EMFILE => "this program has too many files open",
        libc::ENFILE => "all programs on this machine together have too many files open",
        libc::ELOOP => "its links point to each other in a circle",
        libc::ENAMETOOLONG => "the name is too long",
        libc::EXDEV => "the two are on different disks",
        libc::EIO => "the disk could not be read or written",
        libc::EBUSY => "it is in use",
        libc::EFBIG => "the file would be too large",
        libc::ETXTBSY => "it is a program that runs",
        libc::EMLINK => "it has too many links",
        libc::ENXIO => "no other program uses the other end",
        libc::ENODEV => "there is no such device",
        libc::EOPNOTSUPP => "this disk cannot do that",
        libc::EINVAL => "the system does not allow this here",
        _ => return None,
    };
    Some(found)
}

#[cfg(test)]
mod tests {
    use std::io;

    use asterion_abi::is_variant;
    use asterion_runtime_values::values;

    use super::{Failed, FileProblem, of};

    // [PRG-13]
    #[test]
    fn a_problem_has_the_number_of_its_variant_in_the_library() {
        for problem in [
            FileProblem::NotFound,
            FileProblem::NoFolder,
            FileProblem::NotAllowed,
            FileProblem::WrongMode,
            FileProblem::IsFolder,
            FileProblem::NotFolder,
            FileProblem::Exists,
            FileProblem::NotEmpty,
            FileProblem::NotText,
            FileProblem::NoSpace,
            FileProblem::Other(String::new()),
        ] {
            let number = values::tag(problem.object());
            let name = format!("{problem:?}");
            assert!(
                is_variant("system/files/kinds FileProblem", number, &name),
                "{name}"
            );
        }
    }

    // [PRG-13]
    #[test]
    fn errors_of_the_system_are_problems_in_plain_words() {
        let error = io::Error::from_raw_os_error;
        assert_eq!(of(&error(libc::ENOENT)), FileProblem::NotFound);
        assert_eq!(of(&error(libc::ENOSPC)), FileProblem::NoSpace);
        let circle = FileProblem::Other("its links point to each other in a circle".to_owned());
        assert_eq!(of(&error(libc::ELOOP)), circle);
    }

    // [PRG-13]
    #[test]
    fn what_cannot_be_made_has_no_folder() {
        let missing = io::Error::from_raw_os_error(libc::ENOENT);
        let failed = Failed::to_make("create", "a/b", &missing);
        assert_eq!(failed.problem, FileProblem::NoFolder);
        assert_eq!(
            Failed::of("open", "a/b", &missing).problem,
            FileProblem::NotFound
        );
    }
}
