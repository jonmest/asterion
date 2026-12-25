//! What went wrong with the network: from the errors of the system (PRG-17).

use std::io;

use crate::names::Unknown;
use crate::results;

/// What a connection can fail with: the variants of `TcpProblem` that this crate makes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NetProblem {
    BadAddress,
    InUse,
    Refused,
    NotAllowed,
    TimedOut,
    Closed,
    /// Another problem, with the message of the system.
    Other(String),
}

impl NetProblem {
    /// The `TcpProblem` value. The numbers are those of the declaration in `std/net/tcp`.
    pub(crate) fn object(&self) -> u64 {
        match self {
            NetProblem::BadAddress => results::problem(0, None),
            NetProblem::InUse => results::problem(1, None),
            NetProblem::Refused => results::problem(2, None),
            NetProblem::NotAllowed => results::problem(3, None),
            NetProblem::TimedOut => results::problem(4, None),
            NetProblem::Closed => results::problem(5, None),
            NetProblem::Other(message) => results::problem(8, Some(message)),
        }
    }

    /// `Err` of a `TcpError` with the address and this problem.
    pub(crate) fn failure(&self, address: &str) -> u64 {
        results::err(results::error(address, self.object()))
    }
}

/// The problem of an error of the system for a call such as `connect` with an address.
pub(crate) fn of(error: &io::Error, call: &str, address: &str) -> NetProblem {
    match error.raw_os_error() {
        Some(libc::EADDRINUSE) => NetProblem::InUse,
        Some(libc::ECONNREFUSED) => NetProblem::Refused,
        Some(libc::ETIMEDOUT) => NetProblem::TimedOut,
        Some(libc::EACCES | libc::EPERM) => NetProblem::NotAllowed,
        Some(libc::EINVAL | libc::EADDRNOTAVAIL) => NetProblem::BadAddress,
        Some(number) => NetProblem::Other(message(number, error, call, address)),
        None => NetProblem::Other(error.to_string()),
    }
}

/// The problem of a name without an address.
pub(crate) fn of_name(unknown: Unknown) -> NetProblem {
    match unknown {
        Unknown::NoSuchName => NetProblem::BadAddress,
        Unknown::NoAnswer => NetProblem::Other(unknown.to_string()),
    }
}

/// The message of Node for an error, such as `connect ETIMEDOUT 10.0.0.1:80`.
fn message(number: i32, error: &io::Error, call: &str, address: &str) -> String {
    let code = match number {
        libc::ECONNRESET => "ECONNRESET",
        libc::ENETUNREACH => "ENETUNREACH",
        libc::EHOSTUNREACH => "EHOSTUNREACH",
        libc::EPIPE => "EPIPE",
        libc::EMFILE => "EMFILE",
        libc::ENFILE => "ENFILE",
        _ => return error.to_string(),
    };
    format!("{call} {code} {address}")
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::{NetProblem, of};

    #[test]
    fn errors_of_the_system_are_the_problems_of_javascript() {
        let used = io::Error::from_raw_os_error(libc::EADDRINUSE);
        assert_eq!(of(&used, "listen", "a:1"), NetProblem::InUse);
        let late = io::Error::from_raw_os_error(libc::ETIMEDOUT);
        assert_eq!(of(&late, "connect", "a:1"), NetProblem::TimedOut);
        let away = io::Error::from_raw_os_error(libc::EHOSTUNREACH);
        let expected = NetProblem::Other("connect EHOSTUNREACH a:1".to_owned());
        assert_eq!(of(&away, "connect", "a:1"), expected);
    }
}
