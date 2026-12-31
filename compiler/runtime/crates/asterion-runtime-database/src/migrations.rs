//! Which migrations a database still needs. How they are applied is the work of each client.

use crate::problems::Problem;

/// A change of the tables, with a name that no other one in its list has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// The name.
    pub name: String,
    /// The statements, as they stand in a file.
    pub sql: String,
    /// How they run.
    pub runs: Runs,
}

/// How the statements of a migration run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// All of them are one transaction.
    InTransaction,
    /// One after the other, and each is kept at once.
    OneByOne,
}

/// A migration that the database has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// Its name.
    pub name: String,
    /// What `Migration::text` gave.
    pub text: String,
}

/// What a migration that the program does not know can mean.
const ANOTHER_PROGRAM: &str = "; if another program made this database, this one needs its own, or \
                               a schema of its own";

/// An older version of the language kept the statements of a migration as an array.
const OLD_TABLE: &str = "the table `asterion_migrations` is from an older version of Asterion: rename \
     its column `statements` to `sql`, put the whole `sql` of each migration into it, and add the \
     column `took_ms` (bigint not null default 0)";

impl Applied {
    /// The problem of reading which migrations were applied, with what to do if the table has other
    /// columns.
    #[must_use]
    pub fn unread(problem: Problem) -> Problem {
        if let Problem::Rejected { code, message } = &problem
            && (code == "42703" || message.starts_with("no such column"))
        {
            return Problem::Rejected {
                code: code.clone(),
                message: OLD_TABLE.to_owned(),
            };
        }
        problem
    }
}

impl Migration {
    /// The statements without what does not count: how lines end, and spaces there.
    #[must_use]
    pub fn text(&self) -> String {
        let lines: Vec<&str> = self.sql.lines().map(str::trim_end).collect();
        lines.join("\n").trim().to_owned()
    }

    /// The problem of this migration.
    #[must_use]
    pub fn failed(&self, problem: String) -> Problem {
        Problem::BadMigration {
            name: self.name.clone(),
            problem,
        }
    }

    /// The problem of a statement of this migration, the first of which has the number 0.
    #[must_use]
    pub fn failed_at(&self, number: usize, count: usize, problem: Problem) -> Problem {
        let place = if count == 1 {
            String::new()
        } else {
            format!(" at its statement {}", number + 1)
        };
        let message = match &problem {
            Problem::Rejected { code, message }
                if self.runs == Runs::InTransaction && needs_to_be_alone(code, message) =>
            {
                format!(
                    "{message} ({code}): this statement cannot be in a transaction, so the migration \
                     needs `runs: OneByOne`"
                )
            }
            Problem::Rejected { code, message } => format!("{message} ({code})"),
            Problem::Violated { message, .. }
            | Problem::BadValue(message)
            | Problem::BadInput(message) => message.clone(),
            // These say whether trying again helps.
            Problem::NotConnected(_)
            | Problem::ConnectionLost(_)
            | Problem::TimedOut(_)
            | Problem::Conflict(_)
            | Problem::TooLarge { .. }
            | Problem::BadMigration { .. } => return problem,
        };
        self.failed(format!("failed{place}: {message}"))
    }

    /// The problem of a statement that would end the transaction of the migration.
    #[must_use]
    pub fn breaks(&self, word: &str) -> Problem {
        self.failed(format!(
            "contains the statement `{word}`: leave it out, because a migration already runs in \
             one transaction, or in none with `runs: OneByOne`"
        ))
    }

    /// The problem of a migration without statements.
    #[must_use]
    pub fn is_empty(&self) -> Problem {
        self.failed("has no statement".to_owned())
    }

    /// The place of the first migration of `all` that is not applied. The database can have more than
    /// the program knows, after all of those that it knows: then a newer version was here, and this one
    /// was started again.
    ///
    /// # Errors
    /// One that was applied is another one now, or two have the same name.
    pub fn next(all: &[Migration], applied: &[Applied]) -> Result<Option<usize>, Problem> {
        for (position, migration) in all.iter().enumerate() {
            if migration.name.trim().is_empty() {
                return Err(migration.failed("needs a name".to_owned()));
            }
            // `SQLite` would take it for the end of the statements, and say nothing about the rest.
            if migration.sql.contains('\0') {
                let problem = "has a character with the number 0, which no SQL has";
                return Err(migration.failed(problem.to_owned()));
            }
            let mut before = all.iter().take(position);
            if before.any(|other| other.name == migration.name) {
                return Err(migration.failed("is in the list twice".to_owned()));
            }
        }
        for (position, migration) in all.iter().enumerate() {
            let Some(Applied { name, text }) = applied.get(position) else {
                return Ok(Some(position));
            };
            if *name != migration.name {
                // Two programs with one database look like this.
                let is_known = all.iter().any(|own| own.name == *name);
                let advice = if is_known { "" } else { ANOTHER_PROGRAM };
                return Err(Problem::BadMigration {
                    name: name.clone(),
                    problem: format!(
                        "was applied, but the program now has `{}` at its position{advice}",
                        migration.name
                    ),
                });
            }
            if *text != migration.text() {
                return Err(migration.failed("was changed after it was applied".to_owned()));
            }
        }
        Ok(None)
    }
}

/// Whether a database refused a statement only because it was in a transaction: `vacuum`, or
/// `create index concurrently` of Postgres.
fn needs_to_be_alone(code: &str, message: &str) -> bool {
    code == "25001" || message == "cannot VACUUM from within a transaction"
}

#[cfg(test)]
mod tests {
    use super::{Applied, Migration, Runs};
    use crate::problems::Problem;

    fn migration(name: &str, sql: &str) -> Migration {
        Migration {
            name: name.to_owned(),
            sql: sql.to_owned(),
            runs: Runs::InTransaction,
        }
    }

    // [PRG-222]
    #[test]
    fn a_statement_that_has_to_be_alone_says_how() {
        let refused = |runs, code: &str, message: &str| {
            let of = Migration {
                runs,
                ..migration("a", "vacuum")
            };
            let problem = Problem::Rejected {
                code: code.to_owned(),
                message: message.to_owned(),
            };
            format!("{:?}", of.failed_at(0, 1, problem))
        };
        let vacuum = "cannot VACUUM from within a transaction";
        let how = "needs `runs: OneByOne`";
        assert!(refused(Runs::InTransaction, "SQLITE_ERROR", vacuum).contains(how));
        assert!(refused(Runs::InTransaction, "25001", "not in a block").contains(how));
        assert!(!refused(Runs::InTransaction, "42601", "syntax").contains(how));
        assert!(!refused(Runs::OneByOne, "25001", "not in a block").contains(how));
    }

    // [PRG-222]
    #[test]
    fn how_lines_end_does_not_count() {
        assert_eq!(migration("a", "\na;  \r\n\tb;\r\n\n").text(), "a;\n\tb;");
        assert_ne!(migration("a", "a  b").text(), migration("a", "a b").text());
    }

    // [PRG-222]
    #[test]
    fn the_next_migration_is_the_first_that_the_database_does_not_have() {
        let all = [migration("1", "a"), migration("2", "b")];
        let applied = |names: &[(&str, &str)]| -> Vec<Applied> {
            let made = names.iter().map(|&(name, text)| Applied {
                name: name.to_owned(),
                text: text.to_owned(),
            });
            made.collect()
        };
        assert_eq!(Migration::next(&all, &[]), Ok(Some(0)));
        assert_eq!(Migration::next(&all, &applied(&[("1", "a")])), Ok(Some(1)));
        let more = applied(&[("1", "a"), ("2", "b"), ("3", "c")]);
        assert_eq!(Migration::next(&all, &more), Ok(None));
        assert!(Migration::next(&all, &applied(&[("1", "c")])).is_err());
        assert!(Migration::next(&all, &applied(&[("2", "b")])).is_err());
        let told = |names: &[(&str, &str)]| format!("{:?}", Migration::next(&all, &applied(names)));
        assert!(told(&[("books", "a")]).contains("if another program made this database"));
        assert!(!told(&[("2", "b")]).contains("another program"));
        let twice = [migration("1", "a"), migration("1", "b")];
        assert!(Migration::next(&twice, &[]).is_err());
        assert!(Migration::next(&[migration(" ", "a")], &[]).is_err());
        assert!(Migration::next(&[migration("1", "a;\0 b")], &[]).is_err());
    }
}
