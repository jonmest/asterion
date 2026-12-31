//! The codes of `SQLite` as the problems that all databases have.

use std::time::Duration;

use asterion_runtime_database::Problem;
use rusqlite::Error;
use rusqlite::ffi::{
    SQLITE_BUSY, SQLITE_BUSY_SNAPSHOT, SQLITE_CONSTRAINT_DATATYPE, SQLITE_INTERRUPT, SQLITE_LOCKED,
    SQLITE_MISMATCH, SQLITE_TOOBIG,
};

use crate::settings::Settings;

/// The longest time that `SQLite` can wait for another program: it counts milliseconds in an `i32`.
pub(crate) const LONGEST: Duration = Duration::from_secs(1_000_000);

/// The problem of an error while a file was opened.
pub(crate) fn of_opening(error: &Error) -> Problem {
    Problem::NotConnected(message(error))
}

/// The code of an error with its details, if `SQLite` gave it.
pub(crate) fn code(error: &Error) -> Option<i32> {
    if let Error::SqliteFailure(code, _) | Error::SqlInputError { error: code, .. } = error {
        Some(code.extended_code.get())
    } else {
        None
    }
}

/// Whether another program is in the way.
pub(crate) fn is_busy(error: &Error) -> bool {
    code(error).is_some_and(|code| code & 0xff == SQLITE_BUSY)
}

/// The problem of an error of `SQLite`.
pub(crate) fn of(error: &Error, settings: &Settings) -> Problem {
    let message = message(error);
    let Some(code) = code(error) else {
        return rejected("SQLITE_MISUSE", message);
    };
    match (code, code & 0xff) {
        (SQLITE_BUSY_SNAPSHOT, _) => Problem::Conflict(message),
        // The second one is for a primary key that is a whole number.
        (SQLITE_CONSTRAINT_DATATYPE, _) | (_, SQLITE_MISMATCH) => Problem::BadValue(message),
        (_, SQLITE_INTERRUPT) => Problem::late(settings.limit),
        (_, SQLITE_BUSY | SQLITE_LOCKED) => Problem::Conflict(format!(
            "another program was changing the database for longer than `wait` ({:?})",
            settings.wait
        )),
        (_, SQLITE_TOOBIG) => Problem::BadInput(message),
        (_, first) => rejected(name(first), message),
    }
}

fn rejected(code: &str, message: String) -> Problem {
    Problem::Rejected {
        code: code.to_owned(),
        message,
    }
}

/// What the client refuses itself.
pub(crate) fn refused(message: &str) -> Problem {
    rejected("SQLITE_MISUSE", message.to_owned())
}

/// A problem with `end` after its message.
pub(crate) fn with(problem: Problem, end: &str) -> Problem {
    let mut problem = problem;
    match &mut problem {
        Problem::Violated { message, .. }
        | Problem::Rejected { message, .. }
        | Problem::BadValue(message)
        | Problem::BadInput(message) => message.push_str(end),
        Problem::NotConnected(_)
        | Problem::ConnectionLost(_)
        | Problem::TimedOut(_)
        | Problem::Conflict(_)
        | Problem::TooLarge { .. }
        | Problem::BadMigration { .. } => {}
    }
    problem
}

/// What `SQLite` says about an error.
pub(crate) fn message(error: &Error) -> String {
    if let Error::SqliteFailure(_, Some(message)) | Error::SqlInputError { msg: message, .. } =
        error
    {
        message.clone()
    } else if matches!(error, Error::MultipleStatement) {
        "this text has several statements, and only one can run at a time".to_owned()
    } else {
        error.to_string()
    }
}

/// The name that `SQLite` gives the first byte of a code.
fn name(code: i32) -> &'static str {
    match code {
        2 => "SQLITE_INTERNAL",
        3 => "SQLITE_PERM",
        4 => "SQLITE_ABORT",
        7 => "SQLITE_NOMEM",
        8 => "SQLITE_READONLY",
        10 => "SQLITE_IOERR",
        11 => "SQLITE_CORRUPT",
        12 => "SQLITE_NOTFOUND",
        13 => "SQLITE_FULL",
        14 => "SQLITE_CANTOPEN",
        15 => "SQLITE_PROTOCOL",
        17 => "SQLITE_SCHEMA",
        18 => "SQLITE_TOOBIG",
        19 => "SQLITE_CONSTRAINT",
        21 => "SQLITE_MISUSE",
        22 => "SQLITE_NOLFS",
        23 => "SQLITE_AUTH",
        25 => "SQLITE_RANGE",
        26 => "SQLITE_NOTADB",
        _ => "SQLITE_ERROR",
    }
}
