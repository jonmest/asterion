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

/// The parts of a statement that mean something: a word, a name or a text in quotes, or a sign. Space and
/// comments are none.
struct Parts<'text> {
    text: &'text str,
    at: usize,
}

fn parts(text: &str) -> Parts<'_> {
    Parts { text, at: 0 }
}

/// How long the part at the start of `rest` is.
fn length(rest: &str) -> usize {
    let in_word = |character: char| character.is_alphanumeric() || matches!(character, '_' | '$');
    let first = rest.chars().next().unwrap_or(' ');
    let after = rest.get(first.len_utf8()..).unwrap_or_default();
    match first {
        // A quote inside is written twice, which reads as the end and the start of another part. Nothing here asks
        // for more.
        '\'' | '"' | '`' => after.find(first).map_or(rest.len(), |end| end + 2),
        '[' => after.find(']').map_or(rest.len(), |end| end + 2),
        _ if in_word(first) => rest.find(|other| !in_word(other)).unwrap_or(rest.len()),
        _ => first.len_utf8(),
    }
}

impl<'text> Iterator for Parts<'text> {
    type Item = &'text str;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let rest = self.text.get(self.at..)?;
            let start = rest.trim_start();
            self.at += rest.len() - start.len();
            let skipped = if start.starts_with("--") {
                start.find('\n')
            } else if start.starts_with("/*") {
                start
                    .get(2..)
                    .and_then(|inside| inside.find("*/"))
                    .map(|end| end + 4)
            } else {
                break;
            };
            self.at += skipped.unwrap_or(start.len());
        }
        let start = self.at;
        let rest = self.text.get(start..).filter(|rest| !rest.is_empty())?;
        let part = rest.get(..length(rest))?;
        self.at += part.len();
        Some(part)
    }
}

/// The first words of the statements that begin or end a transaction.
pub(crate) const ENDS: [&str; 6] = ["begin", "commit", "end", "rollback", "savepoint", "release"];

/// The first word of a statement, in the letters that it is written in. Comments before it do not count.
pub(crate) fn first_word(text: &str) -> &str {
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
    let mut words = rest.split(|character: char| !character.is_ascii_alphabetic());
    words.find(|word| !word.is_empty()).unwrap_or_default()
}

/// Whether `word` is one of these, in small letters or in large ones.
pub(crate) fn is_one_of(word: &str, words: &[&str]) -> bool {
    words.iter().any(|known| word.eq_ignore_ascii_case(known))
}

/// Whether a statement looks as if it only reads. `SQLite` says whether it does.
pub(crate) fn may_read(text: &str) -> bool {
    let reading = ["select", "with", "values", "explain", "pragma"];
    is_one_of(first_word(text), &reading)
}

/// The settings that `SQLite` keeps for one connection.
const SETTINGS: [&str; 33] = [
    "analysis_limit",
    "automatic_index",
    "busy_timeout",
    "cache_size",
    "cache_spill",
    "case_sensitive_like",
    "cell_size_check",
    "checkpoint_fullfsync",
    "count_changes",
    "empty_result_callbacks",
    "foreign_keys",
    "full_column_names",
    "fullfsync",
    "hard_heap_limit",
    "ignore_check_constraints",
    "journal_size_limit",
    "legacy_alter_table",
    "locking_mode",
    "mmap_size",
    "query_only",
    "read_uncommitted",
    "recursive_triggers",
    "reverse_unordered_selects",
    "secure_delete",
    "short_column_names",
    "soft_heap_limit",
    "synchronous",
    "temp_store",
    "temp_store_directory",
    "threads",
    "trusted_schema",
    "wal_autocheckpoint",
    "writable_schema",
];

/// What a statement changes for one connection only, while the program has several: another database, or a setting.
pub(crate) fn of_one_connection(text: &str) -> Option<String> {
    let first = first_word(text);
    if is_one_of(first, &["attach", "detach"]) {
        return Some(format!("`{}`", first.to_ascii_lowercase()));
    }
    if !is_one_of(first, &["pragma"]) {
        return None;
    }
    let all: Vec<&str> = parts(text).take(5).collect();
    let (name, mark) = match all.as_slice() {
        [_, _, ".", name, mark, ..] | [_, name, mark, ..] => (name.to_ascii_lowercase(), *mark),
        _ => return None,
    };
    let is_set = mark == "=" || mark == "(";
    (is_set && SETTINGS.contains(&name.as_str())).then(|| format!("`pragma {name}` with a value"))
}

/// Whether a statement makes a table.
pub(crate) fn makes_one(text: &str) -> bool {
    let mut parts = parts(text);
    let is_made = |part: &str| is_one_of(part, &["create"]);
    parts.next().is_some_and(is_made)
        && parts
            .find(|part| !is_one_of(part, &["temp", "temporary"]))
            .is_some_and(|part| is_one_of(part, &["table"]))
}

/// Whether a statement that makes a table fills it with the rows of a query, as `create table a as select ..`.
fn is_copy(text: &str) -> bool {
    parts(text)
        .find(|part| *part == "(" || part.eq_ignore_ascii_case("as"))
        .is_some_and(|part| part != "(")
}

fn loose(connection: &Connection) -> rusqlite::Result<Vec<String>> {
    let mut statement = connection.prepare_cached(LOOSE)?;
    statement.query_map([], |row| row.get(0))?.collect()
}

/// Runs `text`, which makes a table, and refuses it if the columns would take values of every type. The
/// statement itself is never changed: the message says what to write.
pub(crate) fn strictly<T>(
    connection: &Connection,
    settings: &Settings,
    text: &str,
    run: impl FnOnce(&str) -> Result<T, Problem>,
) -> Result<T, Problem> {
    if is_copy(text) {
        return Err(problems::refused(
            "`create table .. as select` makes a table that accepts values of any type: write the \
             columns with their types, and then `insert into .. select ..`",
        ));
    }
    let failed = |error: rusqlite::Error| problems::of(&error, settings);
    let before = loose(connection).map_err(failed)?;
    let command = |text: &str| connection.execute_batch(text).map_err(failed);
    command("savepoint asterion_table")?;
    let mut made = run(text);
    let after = loose(connection).map_err(failed)?;
    let is_new = |name: &&String| !before.contains(name);
    if made.is_ok()
        && let Some(name) = after.iter().find(is_new)
    {
        made = Err(not_strict(name, text));
    }
    if made.is_err() {
        command("rollback to savepoint asterion_table")?;
    }
    command("release savepoint asterion_table")?;
    made
}

/// The problem of a table that is not strict, with the end that its statement needs.
fn not_strict(name: &str, text: &str) -> Problem {
    let last = parts(text).filter(|part| *part != ";").last();
    let has_no_row_id = last.is_some_and(|last| last.eq_ignore_ascii_case("rowid"));
    let end = if has_no_row_id {
        "`) without rowid, strict`"
    } else {
        "`) strict`"
    };
    let name = name.split_once('.').map_or(name, |(_, name)| name);
    problems::refused(&format!(
        "the table `{name}` would accept values of any type in each column: write {end} at the end \
         of the statement"
    ))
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
        message: format!("a row of `{table}` refers to a row of `{other}` that does not exist"),
        table,
    }))
}

#[cfg(test)]
mod tests {
    use super::{first_word, is_copy, makes_one, may_read, not_strict, of_one_connection};

    // [PRG-70]
    #[test]
    fn the_first_words_say_what_a_statement_is() {
        assert!(makes_one("\n  Create TEMP table a (b int)"));
        assert!(makes_one("create table if not exists a (b int)"));
        assert!(!makes_one("create virtual table a using fts5(b)"));
        assert!(!makes_one("create unique index a on table_b (c)"));
        assert!(may_read("(select 1)"));
        assert!(may_read(
            "with a as (select 1) insert into b select * from a"
        ));
        assert!(!may_read("insert into a select 1"));
        assert_eq!(first_word("-- a\n /* b */ Commit;"), "Commit");
        assert_eq!(first_word(" -- a"), "");
    }

    // [PRG-70]
    #[test]
    fn a_table_is_strict_whatever_stands_around_it() {
        for text in [
            "create table a (b int); -- done",
            "create table a (b int) /* as it was */ ;",
            "/*/ as */ create table a (b int)",
            "create -- the first\n table a (b int)",
            "create table \"a\"\"as\".[as] (b int default ')')",
        ] {
            assert!(makes_one(text) && !is_copy(text), "{text}");
        }
        for text in [
            "create table a as select 1",
            "create table a as select (1)",
            "create temp table if not exists \"a\" AS values (1)",
        ] {
            assert!(makes_one(text) && is_copy(text), "{text}");
        }
        assert!(makes_one("create table") && !is_copy("create table"));
    }

    // [PRG-70]
    #[test]
    fn a_table_that_is_not_strict_says_what_its_statement_needs() {
        for (text, end) in [
            (
                "create table a (b int);\n",
                "write `) strict` at the end of the statement",
            ),
            ("create table a (b int); -- done", "write `) strict`"),
            (
                "create table a (b int) without rowid -- it's one",
                "write `) without rowid, strict`",
            ),
        ] {
            let said = format!("{:?}", not_strict("main.a", text));
            assert!(
                said.contains(end) && said.contains("the table `a`"),
                "{said}"
            );
        }
    }

    // [PRG-70]
    #[test]
    fn what_belongs_to_one_connection_is_known() {
        for text in [
            "pragma foreign_keys = off",
            "PRAGMA main.Query_Only=1;",
            "/* a */ pragma cache_size(10)",
            "attach 'a.db' as a",
            "detach database a",
        ] {
            assert!(of_one_connection(text).is_some(), "{text}");
        }
        for text in [
            "pragma foreign_keys",
            "pragma user_version = 7",
            "pragma table_info(a)",
            "pragma defer_foreign_keys = on",
            "select 'pragma foreign_keys = off'",
            "pragma",
            "",
        ] {
            assert_eq!(of_one_connection(text), None, "{text}");
        }
    }
}
