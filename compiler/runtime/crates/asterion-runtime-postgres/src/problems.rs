//! What went wrong with Postgres, as the problems that all databases have.

use std::error::Error as _;

use asterion_runtime_database::{Constraint, Problem};
use tokio_postgres::Error;
use tokio_postgres::error::DbError;

/// The problem of an error of the driver on a connection that was open.
pub(crate) fn of(error: &Error) -> Problem {
    match error.as_db_error() {
        Some(error) => of_server(error),
        None => Problem::ConnectionLost(whole_text(error)),
    }
}

/// The problem of an error of the driver while it connected.
pub(crate) fn of_connecting(error: &Error) -> Problem {
    let text = match error.as_db_error() {
        Some(error) => error.message().to_owned(),
        None => whole_text(error),
    };
    if text.contains("server does not support TLS") {
        return Problem::NotConnected(
            "the server does not speak TLS; `?sslmode=disable` at the end of the address \
             connects without it"
                .to_owned(),
        );
    }
    Problem::NotConnected(text)
}

/// The problem of an error that the server sent.
fn of_server(error: &DbError) -> Problem {
    let message = error.message().to_owned();
    let constraint = match error.code().code() {
        "23505" => Constraint::Unique,
        // The second one is for `on delete restrict`.
        "23503" | "23001" => Constraint::ForeignKey,
        "23514" => Constraint::Check,
        "23502" => Constraint::NotNull,
        "23P01" => Constraint::Exclusion,
        // A serialization failure, and two transactions that wait for each other.
        "40001" | "40P01" => return Problem::Conflict(message),
        // Canceled by a limit of the server, and a lock that did not come in time.
        "57014" | "55P03" => return Problem::TimedOut(message),
        // The server ends, or it lost the connection.
        "57P01" | "57P02" | "57P03" | "57P05" | "08000" | "08003" | "08006" => {
            return Problem::ConnectionLost(message);
        }
        code => {
            let detail = error.detail().or(error.hint()).map(str::to_owned);
            return Problem::Rejected {
                code: code.to_owned(),
                message,
                detail,
            };
        }
    };
    // A column that cannot be null has no constraint with a name before Postgres 18.
    let name = if constraint == Constraint::NotNull {
        error.column()
    } else {
        error.constraint()
    };
    Problem::Violated {
        constraint,
        name: name.unwrap_or_default().to_owned(),
        table: error.table().unwrap_or_default().to_owned(),
        message,
    }
}

/// The text of an error with those of its causes that it does not say itself.
fn whole_text(error: &Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(found) = cause {
        let more = found.to_string();
        if !text.contains(&more) {
            text = format!("{text}: {more}");
        }
        cause = found.source();
    }
    text
}
