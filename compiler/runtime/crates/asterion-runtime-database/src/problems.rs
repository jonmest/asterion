//! What went wrong with a database: the variants of `DatabaseError` that a client makes.

use std::time::Duration;

use asterion_runtime_io::results;
use asterion_runtime_values::{text, values};

/// The code of Postgres for something that it does not do.
pub const UNSUPPORTED: &str = "0A000";

/// The code of Postgres for something that is larger than a program can have.
const TOO_LARGE: &str = "54000";

/// The rule that a change broke: the variants of `Constraint`, in the order of its declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Constraint {
    /// `unique` or `primary key`.
    Unique,
    /// `references`.
    ForeignKey,
    /// `check`.
    Check,
    /// `not null`.
    NotNull,
    /// `exclude`, which only Postgres has.
    Exclusion,
}

/// A failure of the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// No connection could be opened.
    NotConnected(String),
    /// The connection was lost.
    ConnectionLost(String),
    /// A time limit ran out.
    TimedOut(String),
    /// A change broke a rule of a table.
    Violated {
        /// The kind of rule.
        constraint: Constraint,
        /// The name of the rule, or of the column for `NotNull`.
        name: String,
        /// The table.
        table: String,
        /// What the database says.
        message: String,
    },
    /// Another transaction came in between.
    Conflict(String),
    /// The database refused the statement for another reason.
    Rejected {
        /// The code that the database gives the reason.
        code: String,
        /// What the database says.
        message: String,
    },
    /// A value does not fit its place in the statement.
    BadValue(String),
    /// The answer would take more memory than an answer can.
    TooLarge {
        /// The most bytes that an answer can take.
        most_bytes: usize,
        /// What became of the statement.
        message: String,
    },
    /// The migrations do not fit the database, or a statement of one failed.
    BadMigration {
        /// The name of the migration.
        name: String,
        /// What is wrong, as it stands after the name.
        problem: String,
    },
}

impl Problem {
    /// The problem of a statement that took too long.
    #[must_use]
    pub fn late(limit: Duration) -> Problem {
        Problem::TimedOut(format!("a statement took longer than {limit:?}"))
    }

    /// The problem of a statement with another number of values than it has places for them.
    #[must_use]
    pub fn places(places: usize, given: usize) -> Problem {
        Problem::BadValue(format!(
            "the statement has {places} places for values, and {given} were given; a `${{}}` cannot \
             stand inside of quotes"
        ))
    }

    /// The problem of something that the client of a database does not do yet.
    #[must_use]
    pub fn unfinished(what: &str) -> Problem {
        Problem::Rejected {
            code: UNSUPPORTED.to_owned(),
            message: format!("{what} is not supported yet for this database"),
        }
    }

    /// The text of the problem.
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Problem::NotConnected(message)
            | Problem::ConnectionLost(message)
            | Problem::TimedOut(message)
            | Problem::Violated { message, .. }
            | Problem::Conflict(message)
            | Problem::Rejected { message, .. }
            | Problem::BadValue(message)
            | Problem::TooLarge { message, .. }
            | Problem::BadMigration {
                problem: message, ..
            } => message,
        }
    }

    /// `Err` of a new `DatabaseError` with this problem.
    #[must_use]
    pub fn failure(&self) -> u64 {
        let made = match self {
            Problem::NotConnected(message) => results::problem(0, Some(message)),
            Problem::ConnectionLost(message) => results::problem(1, Some(message)),
            Problem::TimedOut(message) => results::problem(2, Some(message)),
            Problem::Violated {
                constraint,
                name,
                table,
                message,
            } => {
                let constraint = match constraint {
                    Constraint::Unique => 0,
                    Constraint::ForeignKey => 1,
                    Constraint::Check => 2,
                    Constraint::NotNull => 3,
                    Constraint::Exclusion => 4,
                };
                let made = [
                    results::problem(constraint, None),
                    text::new(name),
                    text::new(table),
                    text::new(message),
                ];
                values::fields(3, &made, 0b1111)
            }
            Problem::Conflict(message) => results::problem(4, Some(message)),
            Problem::Rejected { code, message } => rejected(code, message),
            Problem::BadValue(message) => results::problem(6, Some(message)),
            // `DatabaseError` has no variant of its own for this.
            Problem::TooLarge { message, .. } => rejected(TOO_LARGE, message),
            Problem::BadMigration { name, problem } => {
                values::fields(10, &[text::new(name), text::new(problem)], 0b11)
            }
        };
        results::err(made)
    }
}

/// A new `Rejected`.
fn rejected(code: &str, message: &str) -> u64 {
    values::fields(5, &[text::new(code), text::new(message)], 0b11)
}
