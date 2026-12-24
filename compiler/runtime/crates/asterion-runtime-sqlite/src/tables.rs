//! What a statement is about, as far as the client has to know it, and the rules for tables that
//! `SQLite` does not have on its own.

use asterion_runtime_database::{Constraint, Problem};
use rusqlite::Connection;

use crate::problems;
use crate::settings::Settings;

/// The tables whose columns take values of every type.
const LOOSE: &str = "select schema || '.' || name from pragma_table_list
                     where type = 'table' and not strict and name not like 'sqlite\\_%' escape '\\'
                     order by 1";

/// The first words of a statement, in small letters.
fn words(text: &str) -> impl Iterator<Item = String> {
    let words = text.split(|character: char| !character.is_ascii_alphabetic());
    words
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
}

/// The first words of the statements that begin or end a transaction.
pub(crate) const ENDS: [&str; 6] = ["begin", "commit", "end", "rollback", "savepoint", "release"];

/// The first word of a statement, in small letters. Comments before it do not count.
pub(crate) fn first_word(text: &str) -> String {
    let mut rest = text.trim_start();
    loop {
        let after = if rest.starts_with("--") {
            rest.split_once('\n').map_or("", |parts| parts.1)
        } else if rest.starts_with("/*") {
            rest.split_once("*/").map_or("", |parts| parts.1)
        } else {
            break;
        };
        rest = after.trim_start();
    }
    words(rest).next().unwrap_or_default()
}

/// Whether a statement looks as if it only reads. `SQLite` says whether it does.
pub(crate) fn may_read(text: &str) -> bool {
    let first = first_word(text);
    matches!(
        first.as_str(),
        "select" | "with" | "values" | "explain" | "pragma"
    )
}

/// Whether a statement makes a table.
pub(crate) fn makes_one(text: &str) -> bool {
    first_word(text) == "create"
        && words(text)
            .skip_while(|word| word != "create")
            .skip(1)
            .find(|word| word != "temp" && word != "temporary")
            .as_deref()
            == Some("table")
}

fn loose(connection: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare_cached(LOOSE)?;
    statement.query_map([], |row| row.get(0))?.collect()
}

/// Runs `text`, which makes a table, so that its columns take only values of their types: if it
/// does not say `strict` itself, it runs once more with it.
pub(crate) fn strictly<T>(
    connection: &Connection,
    settings: &Settings,
    text: &str,
    run: impl Fn(&str) -> Result<T, Problem>,
) -> Result<T, Problem> {
    let failed = |error: rusqlite::Error| problems::of(&error, settings);
    let before = loose(connection).map_err(failed)?;
    let command = |text: &str| connection.execute_batch(text).map_err(failed);
    command("savepoint asterion_table")?;
    let mut made = run(text);
    let after = loose(connection).map_err(failed)?;
    if made.is_ok() && after.iter().any(|name| !before.contains(name)) {
        command("rollback to savepoint asterion_table")?;
        made = run(&with_strict(text));
    }
    if made.is_err() {
        command("rollback to savepoint asterion_table")?;
    }
    command("release savepoint asterion_table")?;
    made
}

/// The text of a statement that makes a table, with `strict` at its end.
fn with_strict(text: &str) -> String {
    let text =
        text.trim_end_matches(|character: char| character.is_whitespace() || character == ';');
    let has_more = text.to_ascii_lowercase().ends_with("rowid");
    let comma = if has_more { "," } else { "" };
    // A comment may be in the last line.
    format!("{text}{comma}\nstrict")
}

/// A key that leads nowhere, after the tables were changed.
pub(crate) fn broken_key(connection: &Connection) -> rusqlite::Result<Option<Problem>> {
    let mut statement = connection.prepare("pragma foreign_key_check")?;
    let mut found = statement.query([])?;
    let Some(row) = found.next()? else {
        return Ok(None);
    };
    let (table, other): (String, String) = (row.get(0)?, row.get(2)?);
    Ok(Some(Problem::Violated {
        constraint: Constraint::ForeignKey,
        name: String::new(),
        message: format!("a row of `{table}` refers to a row of `{other}` that is not there"),
        table,
    }))
}

#[cfg(test)]
mod tests {
    use super::{first_word, makes_one, may_read, with_strict};

    // [PRG-70]
    #[test]
    fn the_first_words_say_what_a_statement_is() {
        assert!(makes_one("\n  Create TEMP table a (b int)"));
        assert!(makes_one("create table if not exists a (b int)"));
        assert!(!makes_one("create virtual table a using fts5(b)"));
        assert!(!makes_one("create unique index a on table_b (c)"));
        assert_eq!(
            with_strict("create table a (b int);\n"),
            "create table a (b int)\nstrict"
        );
        assert!(with_strict("create table a (b) without rowid").ends_with("rowid,\nstrict"));
        assert!(may_read("(select 1)"));
        assert!(may_read(
            "with a as (select 1) insert into b select * from a"
        ));
        assert!(!may_read("insert into a select 1"));
        assert_eq!(first_word("-- a\n /* b */ Commit;"), "commit");
        assert_eq!(first_word(" -- a"), "");
    }
}
