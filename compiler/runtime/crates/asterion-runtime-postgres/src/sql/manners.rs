//! What a statement would leave on its connection for whoever uses it next, and statements that
//! are not sent for this reason.

use asterion_runtime_database::{Problem, UNSUPPORTED};

use super::lexer;

/// What a statement does besides its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Manners {
    /// Nothing that outlives it.
    Clean,
    /// It can leave a setting, a temporary table, or a lock on the connection.
    Leaves,
    /// It makes a temporary table, which only the other statements of a transaction can use.
    Temporary,
}

impl Manners {
    /// Why such a statement makes no sense on its own, if it does not.
    pub(crate) fn alone(self) -> Option<Problem> {
        (self == Manners::Temporary).then(|| {
            refused(
                "a temporary table or view is gone after this statement, because the next one may \
                 get another connection: make it and use it in one `database.transaction`",
            )
        })
    }
}

/// What a statement leaves behind, or why it is not sent.
pub(crate) fn manners(text: &str) -> Result<Manners, Problem> {
    let mut manners = Manners::Clean;
    let mut first = String::new();
    let mut is_second = false;
    for word in lexer::words(text) {
        let word = word.to_ascii_lowercase();
        if first.is_empty() {
            check_first(&word)?;
            if matches!(word.as_str(), "set" | "do" | "call" | "create" | "load") {
                manners = Manners::Leaves;
            }
            first = word;
            is_second = true;
            continue;
        }
        if is_second && first == "set" {
            check_setting(&word)?;
        }
        match word.as_str() {
            "stdin" | "stdout" if first == "copy" => {
                return Err(refused(
                    "`copy` cannot be sent as a statement: write `database.insert_all` or \
                     `database.query_stream`, which are as fast",
                ));
            }
            "pg_advisory_lock"
            | "pg_advisory_lock_shared"
            | "pg_try_advisory_lock"
            | "pg_try_advisory_lock_shared" => {
                return Err(refused(&format!(
                    "`{word}` locks for one connection, and the next statement may get another \
                     one: write `{}` in a transaction, which locks until its end",
                    word.replace("advisory", "advisory_xact")
                )));
            }
            "set_config" => manners = Manners::Leaves,
            "temp" | "temporary" if is_second && first == "create" => {
                manners = Manners::Temporary;
            }
            _ => {}
        }
        // `create or replace temp view` has it at another place, which does no harm.
        is_second = false;
    }
    Ok(manners)
}

/// Refuses a statement that begins with a word that only makes sense on a connection of one's own.
fn check_first(word: &str) -> Result<(), Problem> {
    Err(refused(&match word {
        "begin" | "start" | "commit" | "end" | "rollback" | "abort" | "savepoint" | "release" => {
            format!(
                "`{word}` cannot be sent as a statement: write `database.transaction {{ ... }}`, \
                 which begins a transaction and ends it"
            )
        }
        "prepare" => "leave out `prepare`: the next statement may get another connection, and \
                      values are given with `${}`"
            .to_owned(),
        "listen" => "`listen` cannot be sent as a statement: write `postgres.listen`, which has a \
                     connection of its own"
            .to_owned(),
        _ => return Ok(()),
    }))
}

/// Refuses `set` for the whole connection, by the word after it.
fn check_setting(word: &str) -> Result<(), Problem> {
    if matches!(word, "local" | "transaction" | "constraints") {
        return Ok(());
    }
    Err(refused(
        "`set` would change a connection that other code uses next: write `select \
         set_config('app.tenant', ${id}, true)` in a transaction, or \
         `options=-c%20search_path%3Dshop` in the address for every connection",
    ))
}

fn refused(message: &str) -> Problem {
    Problem::Rejected {
        code: UNSUPPORTED.to_owned(),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{Manners, manners};

    // [PRG-127]
    #[test]
    fn what_stays_on_a_connection_is_known_or_refused() {
        for text in [
            "select 1",
            "select 'set_config', \"pg_advisory_lock\" -- begin",
            "insert into settings (begin, commit) values ($1, $2)",
            "select pg_advisory_xact_lock(1)",
            "update t set local = 1",
            "",
            "with set as (select 1) select * from set",
        ] {
            assert_eq!(manners(text), Ok(Manners::Clean), "{text}");
        }
        for text in [
            "set local work_mem = '1MB'",
            "SET TRANSACTION READ ONLY",
            "do $$ begin end $$",
            "call p()",
            "create table a (b int)",
            "select set_config('a.b', $1, false)",
            "/* set */ -- a\n Set constraints all deferred",
        ] {
            assert_eq!(manners(text), Ok(Manners::Leaves), "{text}");
        }
        assert_eq!(
            manners("create TEMP table a (b int)"),
            Ok(Manners::Temporary)
        );
        for text in [
            "begin",
            "  COMMIT;",
            "/* a */ rollback to savepoint s",
            "set search_path = a",
            "set session authorization a",
            "prepare a as select 1",
            "listen jobs",
            "copy t from stdin",
            "select 1, PG_ADVISORY_LOCK(1)",
            "select pg_try_advisory_lock_shared(1)",
        ] {
            assert!(manners(text).is_err(), "{text}");
        }
    }
}
