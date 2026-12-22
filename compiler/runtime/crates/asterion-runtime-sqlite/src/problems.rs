//! The codes of `SQLite` as the problems that all databases have.

use asterion_runtime_database::Problem;
use rusqlite::Error;
use rusqlite::ffi::{
    SQLITE_BUSY, SQLITE_BUSY_SNAPSHOT, SQLITE_CONSTRAINT_DATATYPE, SQLITE_INTERRUPT, SQLITE_LOCKED,
};

use crate::settings::Settings;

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

/// The problem of an error of `SQLite`.
pub(crate) fn of(error: &Error, settings: &Settings) -> Problem {
    let message = message(error);
    let Some(code) = code(error) else {
        return refused("SQLITE_MISUSE", message);
    };
    match (code, code & 0xff) {
        (SQLITE_BUSY_SNAPSHOT, _) => Problem::Conflict(message),
        (SQLITE_CONSTRAINT_DATATYPE, _) => Problem::BadValue(message),
        (_, SQLITE_INTERRUPT) => Problem::late(settings.limit),
        (_, SQLITE_BUSY | SQLITE_LOCKED) => Problem::TimedOut(format!(
            "another program used the database for longer than {:?}",
            settings.wait
        )),
        (_, first) => refused(name(first), message),
    }
}

fn refused(code: &str, message: String) -> Problem {
    Problem::Rejected {
        code: code.to_owned(),
        message,
        detail: None,
    }
}

/// What `SQLite` says about an error.
pub(crate) fn message(error: &Error) -> String {
    if let Error::SqliteFailure(_, Some(message)) | Error::SqlInputError { msg: message, .. } =
        error
    {
        message.clone()
    } else if matches!(error, Error::MultipleStatement) {
        "only one statement can run at a time".to_owned()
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
        20 => "SQLITE_MISMATCH",
        21 => "SQLITE_MISUSE",
        22 => "SQLITE_NOLFS",
        23 => "SQLITE_AUTH",
        25 => "SQLITE_RANGE",
        26 => "SQLITE_NOTADB",
        _ => "SQLITE_ERROR",
    }
}
