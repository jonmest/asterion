//! Which rule of which table a change broke. `SQLite` only says it in its message, such as
//! `UNIQUE constraint failed: orders.customer`, so that is read here. The names are those that
//! Postgres gives the same rules, so that code can know them in both.

use asterion_runtime_database::{Constraint, Problem};
use rusqlite::ffi::{
    SQLITE_CONSTRAINT_CHECK, SQLITE_CONSTRAINT_FOREIGNKEY, SQLITE_CONSTRAINT_NOTNULL,
    SQLITE_CONSTRAINT_PRIMARYKEY, SQLITE_CONSTRAINT_ROWID, SQLITE_CONSTRAINT_TRIGGER,
    SQLITE_CONSTRAINT_UNIQUE,
};
use rusqlite::{Connection, Error};

use crate::problems;
use crate::settings::Settings;

/// What `SQLite` says of a reference that is `restrict`.
const RESTRICTED: &str = "FOREIGN KEY constraint failed";

/// The problem of an error, with the rule that was broken if there is one.
pub(crate) fn explained(connection: &Connection, error: &Error, settings: &Settings) -> Problem {
    let code = problems::code(error);
    let constraint = match code {
        Some(SQLITE_CONSTRAINT_UNIQUE | SQLITE_CONSTRAINT_PRIMARYKEY | SQLITE_CONSTRAINT_ROWID) => {
            Constraint::Unique
        }
        Some(SQLITE_CONSTRAINT_FOREIGNKEY) => Constraint::ForeignKey,
        // `on delete restrict` is a trigger of its own.
        Some(SQLITE_CONSTRAINT_TRIGGER) if problems::message(error) == RESTRICTED => {
            Constraint::ForeignKey
        }
        Some(SQLITE_CONSTRAINT_CHECK) => Constraint::Check,
        Some(SQLITE_CONSTRAINT_NOTNULL) => Constraint::NotNull,
        Some(_) | None => return problems::of(error, settings),
    };
    let message = problems::message(error);
    let place = message.split_once("failed: ").map_or("", |parts| parts.1);
    let (table, name) = match constraint {
        Constraint::Unique => unique(connection, place),
        Constraint::NotNull => match place.split_once('.') {
            Some((table, column)) => (table.to_owned(), column.to_owned()),
            None => (String::new(), place.to_owned()),
        },
        // SQLite does not say the table of these.
        Constraint::Check | Constraint::ForeignKey | Constraint::Exclusion => {
            (String::new(), place.to_owned())
        }
    };
    Problem::Violated {
        constraint,
        name,
        table,
        message,
    }
}

/// The table and the name of a rule of `orders.customer, orders.day` or `index 'by_customer'`.
fn unique(connection: &Connection, place: &str) -> (String, String) {
    if let Some(index) = place.strip_prefix("index '") {
        // A quote in the name is there twice.
        let index = index.strip_suffix('\'').unwrap_or(index).replace("''", "'");
        let table = connection.query_row(
            "select tbl_name from sqlite_schema where type = 'index' and name = ?1",
            [&index],
            |row| row.get(0),
        );
        return (table.unwrap_or_default(), index);
    }
    let table = place.split_once('.').map_or(place, |parts| parts.0);
    let columns: Vec<&str> = place
        .split(", ")
        .filter_map(|column| column.split_once('.').map(|parts| parts.1))
        .collect();
    let named = name(connection, table, &columns.join(","));
    let name = named.unwrap_or_else(|_| format!("{table}_{}_key", columns.join("_")));
    (table.to_owned(), name)
}

/// The name of the index of a table that has these columns: its own if a statement made it, or
/// else the one that Postgres gives a rule in the table.
fn name(connection: &Connection, table: &str, columns: &str) -> rusqlite::Result<String> {
    let index = "select i.name, i.origin from pragma_index_list(?1) as i where i.\"unique\" and (
                   select group_concat(c.name, ',' order by c.seqno)
                   from pragma_index_info(i.name) as c
                 ) = ?2";
    let mut statement = connection.prepare(index)?;
    let mut found = statement.query([table, columns])?;
    let Some(row) = found.next()? else {
        // A key that is a whole number has no index of its own.
        return Ok(format!("{table}_pkey"));
    };
    let origin: String = row.get(1)?;
    Ok(match origin.as_str() {
        "c" => row.get(0)?,
        "pk" => format!("{table}_pkey"),
        _ => format!("{table}_{}_key", columns.replace(',', "_")),
    })
}
