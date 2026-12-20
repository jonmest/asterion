//! What went wrong with a file or folder: the variants of `FileProblem`, from the errors of the
//! system, as the JavaScript target gives them (PRG-13).

use std::io;

use crate::system::results;

/// A variant of `FileProblem`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FileProblem {
    NotFound,
    NotAllowed,
    IsFolder,
    Exists,
    NotText,
    /// Another problem, with the message that Node would give.
    Other(String),
}

impl FileProblem {
    /// The value of `FileProblem`.
    pub(crate) fn object(&self) -> u64 {
        match self {
            FileProblem::NotFound => results::problem(0, None),
            FileProblem::NotAllowed => results::problem(1, None),
            FileProblem::IsFolder => results::problem(2, None),
            FileProblem::Exists => results::problem(3, None),
            FileProblem::NotText => results::problem(4, None),
            FileProblem::Other(message) => results::problem(5, Some(message)),
        }
    }
}

/// A failed call of the system: its name, as Node names it, and the paths that it was given.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Call<'path> {
    pub(crate) name: &'static str,
    pub(crate) path: Option<&'path str>,
    pub(crate) to: Option<&'path str>,
}

/// The problem of an error of the system.
pub(crate) fn of(error: &io::Error, call: Call<'_>) -> FileProblem {
    match error.raw_os_error() {
        Some(libc::ENOENT | libc::ENOTDIR) => FileProblem::NotFound,
        Some(libc::EACCES | libc::EPERM | libc::EBADF) => FileProblem::NotAllowed,
        Some(libc::EISDIR) => FileProblem::IsFolder,
        Some(libc::EEXIST) => FileProblem::Exists,
        Some(number) => FileProblem::Other(message(number, error, call)),
        None => FileProblem::Other(error.to_string()),
    }
}

/// The message of Node for an error, such as `ENOSPC: no space left on device, write`.
fn message(number: i32, error: &io::Error, call: Call<'_>) -> String {
    let Some((code, text)) = described(number) else {
        return error.to_string();
    };
    let path = call
        .path
        .map(|path| format!(" '{path}'"))
        .unwrap_or_default();
    let to = call.to.map(|to| format!(" -> '{to}'")).unwrap_or_default();
    format!("{code}: {text}, {}{path}{to}", call.name)
}

/// The name and text of libuv, which Node uses, for the errors that a file system gives most.
fn described(number: i32) -> Option<(&'static str, &'static str)> {
    let found = match number {
        libc::ENOSPC => ("ENOSPC", "no space left on device"),
        libc::EROFS => ("EROFS", "read-only file system"),
        libc::ENOTEMPTY => ("ENOTEMPTY", "directory not empty"),
        libc::EMFILE => ("EMFILE", "too many open files"),
        libc::ENFILE => ("ENFILE", "file table overflow"),
        libc::ELOOP => ("ELOOP", "too many symbolic links encountered"),
        libc::ENAMETOOLONG => ("ENAMETOOLONG", "name too long"),
        libc::EXDEV => ("EXDEV", "cross-device link not permitted"),
        libc::EIO => ("EIO", "i/o error"),
        libc::EBUSY => ("EBUSY", "resource busy or locked"),
        libc::EINVAL => ("EINVAL", "invalid argument"),
        libc::EFBIG => ("EFBIG", "file too large"),
        libc::ETXTBSY => ("ETXTBSY", "text file is busy"),
        libc::EAGAIN => ("EAGAIN", "resource temporarily unavailable"),
        libc::ENXIO => ("ENXIO", "no such device or address"),
        libc::ENODEV => ("ENODEV", "no such device"),
        _ => return None,
    };
    Some(found)
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{Call, FileProblem, of};

    #[test]
    fn errors_of_the_system_are_the_problems_of_javascript() {
        let call = Call {
            name: "open",
            path: Some("a"),
            to: None,
        };
        let missing = io::Error::from_raw_os_error(libc::ENOENT);
        assert_eq!(of(&missing, call), FileProblem::NotFound);
        let full = io::Error::from_raw_os_error(libc::ENOSPC);
        let expected = "ENOSPC: no space left on device, open 'a'".to_owned();
        assert_eq!(of(&full, call), FileProblem::Other(expected));
        let rename = Call {
            name: "rename",
            path: Some("a"),
            to: Some("b"),
        };
        let across = io::Error::from_raw_os_error(libc::EXDEV);
        let expected = "EXDEV: cross-device link not permitted, rename 'a' -> 'b'".to_owned();
        assert_eq!(of(&across, rename), FileProblem::Other(expected));
    }
}
