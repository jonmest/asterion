//! What went wrong with Postgres, as the problems that all databases have. The kind of a problem
//! says whether something was kept, so that a program knows whether it can try again:
//! `NotConnected` when nothing was, `ConnectionLost` when nobody knows, and `TimedOut` only when
//! the statement was stopped.

use std::time::Duration;

use asterion_runtime_database::{Constraint, MOST_BYTES, Problem, Value};

use crate::value::encode;
use crate::wire::ServerError;

/// Why the work of a connection did not end well.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// The server refused it. The connection still works.
    Refused(Box<ServerError>),
    /// It was not sent. The connection still works.
    Unsent(Problem),
    /// The connection ended.
    Gone(Gone),
    /// The answer has more than an answer can have.
    TooLarge(Kept),
}

/// Whether what a statement changed was kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    Yes,
    No,
    Unknown,
}

/// How a connection ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Gone {
    /// The host and the port of the server.
    pub(crate) place: String,
    /// Why, as this machine saw it.
    pub(crate) why: String,
    /// The last words of the server.
    pub(crate) words: Option<Box<ServerError>>,
}

/// Which work it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// A statement on its own, which is kept when it ends.
    Alone,
    /// In a transaction, which was not committed yet.
    Inside,
    /// The commit.
    Commit,
}

/// How far a statement came.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(crate) enum Stage {
    /// The server was not told to run it.
    #[default]
    Asked,
    /// The server was told to run it.
    Running,
    /// The server said that it ran, and not yet that it is kept.
    Done,
}

/// What is known about work that did not end well.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Case<'work> {
    pub(crate) place: Place,
    pub(crate) stage: Stage,
    /// The limit that ran out, if one did.
    pub(crate) late: Option<Duration>,
    /// The transaction was begun for reading only.
    pub(crate) only_reads: bool,
    /// The text of the statement.
    pub(crate) text: &'work str,
    pub(crate) values: &'work [Value],
}

/// The words after a problem that left nothing behind.
const NOTHING: &str = "nothing was kept";

impl Case<'_> {
    /// The problem of work that did not end well. Without a trouble, the server did not say
    /// anything after its limit and the time that it has to answer.
    pub(crate) fn problem(&self, trouble: Option<Trouble>) -> Problem {
        match trouble {
            None => self.silence(),
            Some(Trouble::Refused(error)) => self.refused(&error),
            Some(Trouble::Unsent(problem)) => problem,
            Some(Trouble::Gone(gone)) => self.gone(gone),
            Some(Trouble::TooLarge(kept)) => {
                let end = match (self.place, kept) {
                    (Place::Alone, Kept::Yes) => "the statement was done",
                    (Place::Alone, Kept::Unknown) => {
                        "it is not known whether the statement was done"
                    }
                    (Place::Alone, Kept::No) | (Place::Inside | Place::Commit, _) => {
                        "the statement was stopped"
                    }
                };
                let message = format!(
                    "the answer is too large: it has more than {} MiB; {end}",
                    MOST_BYTES / 1024 / 1024
                );
                Problem::TooLarge {
                    most_bytes: MOST_BYTES,
                    message,
                }
            }
        }
    }

    fn silence(&self) -> Problem {
        let limit = self.late.unwrap_or_default();
        match self.place {
            Place::Inside => Problem::late(limit),
            Place::Alone if self.stage == Stage::Asked => Problem::late(limit),
            Place::Alone => Problem::ConnectionLost(format!(
                "a statement took longer than {limit:?}, and the server did not say whether it \
                 stopped it"
            )),
            Place::Commit => Problem::ConnectionLost(format!(
                "a commit took longer than {limit:?}, and the server did not say whether the \
                 changes were kept"
            )),
        }
    }

    fn gone(&self, gone: Gone) -> Problem {
        let is_known = match self.place {
            Place::Inside => true,
            Place::Commit => false,
            // The server says that it ends only after it has taken back what it was doing. After
            // the end of a statement, it could have been kept already.
            Place::Alone => {
                let is_shutdown = gone.words.as_ref().is_some_and(|words| words.is_shutdown());
                self.stage == Stage::Asked || (is_shutdown && self.stage == Stage::Running)
            }
        };
        let why = match gone.words {
            Some(words) => format!(
                "the server closed the connection: {}",
                self.hidden(&words.message)
            ),
            None => format!("{}: {}", gone.place, gone.why),
        };
        if is_known {
            Problem::NotConnected(format!("{why}; {NOTHING}"))
        } else {
            Problem::ConnectionLost(why)
        }
    }

    /// The problem of an error that the server sent.
    fn refused(&self, error: &ServerError) -> Problem {
        let message = self.hidden(&error.message);
        let constraint = match error.code.as_str() {
            "23505" => Constraint::Unique,
            // The second one is for `on delete restrict`.
            "23503" | "23001" => Constraint::ForeignKey,
            "23514" => Constraint::Check,
            "23502" => Constraint::NotNull,
            "23P01" => Constraint::Exclusion,
            // A serialization failure, two transactions that wait for each other, and a lock that
            // another one has.
            "40001" | "40P01" | "55P03" => return Problem::Conflict(message),
            "57014" => {
                return self.late.map_or(Problem::TimedOut(message), Problem::late);
            }
            // The server became one that others copy from.
            "25006" if !self.only_reads => {
                return Problem::NotConnected(format!("{message}; {NOTHING}"));
            }
            "40003" => return Problem::ConnectionLost(message),
            // A text that is too long, a number or a time out of range, and a character that the encoding
            // of the database does not have.
            "22001" | "22003" | "22008" | "22021" | "22P05" => {
                return Problem::BadInput(self.placed(message, error));
            }
            code => {
                return Problem::Rejected {
                    code: code.to_owned(),
                    message: self.placed(message, error),
                };
            }
        };
        // A column that cannot be null has no constraint with a name before Postgres 18.
        let name = if constraint == Constraint::NotNull {
            &error.column
        } else {
            &error.constraint
        };
        Problem::Violated {
            constraint,
            name: name.clone().unwrap_or_default(),
            table: error.table.clone().unwrap_or_default(),
            message,
        }
    }

    /// The message with the place in the statement and the hint of the server.
    fn placed(&self, mut message: String, error: &ServerError) -> String {
        let place = error
            .position
            .and_then(|position| position.checked_sub(1))
            .and_then(|before| self.text.char_indices().nth(before))
            .and_then(|(start, _)| self.text.get(start..));
        if let Some(rest) = place {
            message.push_str(" at `");
            message.push_str(&shortened(rest));
            message.push('`');
        }
        if let Some(hint) = &error.hint {
            message.push_str("; ");
            message.push_str(&continued(self.hidden(hint).trim_end_matches('.')));
        }
        message
    }

    /// The message without the values of the statement.
    fn hidden(&self, message: &str) -> String {
        without_values(message, self.values)
    }
}

/// A sentence as a part of another one: only a word in capitals keeps its first letter.
fn continued(sentence: &str) -> String {
    let mut rest = sentence.chars();
    match (rest.next(), rest.clone().next()) {
        (Some(first), Some(second)) if !second.is_uppercase() => {
            format!("{}{}", first.to_lowercase(), rest.as_str())
        }
        _ => sentence.to_owned(),
    }
}

/// How much of a statement a message shows.
const SHOWN: usize = 30;

/// The start of a text on one line.
pub(crate) fn shortened(text: &str) -> String {
    let mut words = text.split_whitespace();
    let mut short = words.next().unwrap_or("").to_owned();
    for word in words {
        if short.chars().count() + word.chars().count() >= SHOWN {
            return format!("{short} ..");
        }
        short.push(' ');
        short.push_str(word);
    }
    if short.chars().count() > 2 * SHOWN {
        let start: String = short.chars().take(2 * SHOWN).collect();
        return format!("{start} ..");
    }
    short
}

/// What stands in a message where a value was.
const HIDDEN: &str = "...";

/// The shortest value that is also taken out where no quotes are around it. A shorter one is a part
/// of too many words that are none.
const SHORTEST: usize = 4;

/// A message of the server without these values, which it repeats in some.
pub(crate) fn without_values(message: &str, values: &[Value]) -> String {
    let mut message = message.to_owned();
    for value in values {
        match value {
            Value::Exact(text) | Value::Text(text) | Value::Document(text) => {
                message = without(message, text);
            }
            Value::Id(digits) => message = without(message, digits),
            Value::Whole(number) => message = without(message, &number.to_string()),
            Value::Large(number) => message = without(message, &number.to_string()),
            Value::Items(items) => message = without_items(&message, items),
            // A statement can make a text of them first, and the server repeats that.
            Value::Float(_)
            | Value::Moment(_)
            | Value::Bytes(_)
            | Value::Length(_)
            | Value::Day(_)
            | Value::Hours(_)
            | Value::Shown { .. } => {
                for text in encode::as_told(value) {
                    message = without(message, &text);
                }
            }
            Value::Null | Value::Flag(_) | Value::Unread => {}
        }
    }
    message
}

/// The server repeats a whole array in quotes, so all that is in such quotes goes with it.
fn without_items(message: &str, items: &[Value]) -> String {
    let message = without_values(message, items);
    match (message.find("\"{"), message.rfind("}\"")) {
        (Some(start), Some(end)) if start < end => {
            let before = message.get(..start).unwrap_or("");
            let after = message.get(end + 2..).unwrap_or("");
            format!("{before}\"{HIDDEN}\"{after}")
        }
        _ => message,
    }
}

fn without(message: String, text: &str) -> String {
    if text.is_empty() || !message.contains(text) {
        return message;
    }
    let mut left = String::with_capacity(message.len());
    let mut rest = message.as_str();
    while let Some(at) = rest.find(text) {
        let (before, found) = rest.split_at_checked(at).unwrap_or((rest, ""));
        let after = found.get(text.len()..).unwrap_or("");
        left.push_str(before);
        let is_quoted = before.ends_with(['"', '\'']) && after.starts_with(['"', '\'']);
        let is_word = text.chars().count() >= SHORTEST
            && !left.ends_with(char::is_alphanumeric)
            && !after.starts_with(char::is_alphanumeric);
        left.push_str(if is_quoted || is_word { HIDDEN } else { text });
        rest = after;
    }
    left.push_str(rest);
    left
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use asterion_runtime_database::{Problem, Value};

    use super::{Case, Gone, Place, Stage, Trouble, shortened, without_values};
    use crate::wire::ServerError;

    const CASE: Case<'_> = Case {
        place: Place::Alone,
        stage: Stage::Running,
        late: None,
        only_reads: false,
        text: "select names from users",
        values: &[],
    };

    fn error(code: &str, message: &str) -> ServerError {
        ServerError {
            code: code.into(),
            message: message.into(),
            ..ServerError::default()
        }
    }

    fn gone(code: Option<&str>) -> Trouble {
        Trouble::Gone(Gone {
            place: "db:5432".into(),
            why: "cut".into(),
            words: code.map(|code| Box::new(error(code, "bye"))),
        })
    }

    // [PRG-126]
    #[test]
    fn a_lost_connection_says_whether_something_can_be_kept() {
        let is_known = |place, stage, trouble| {
            let case = Case {
                place,
                stage,
                ..CASE
            };
            let problem = case.problem(Some(trouble));
            let is_unknown = matches!(problem, Problem::ConnectionLost(_));
            assert!(is_unknown || matches!(problem, Problem::NotConnected(_)));
            !is_unknown
        };
        assert!(is_known(Place::Alone, Stage::Asked, gone(None)));
        assert!(!is_known(Place::Alone, Stage::Running, gone(None)));
        assert!(is_known(Place::Alone, Stage::Running, gone(Some("57P01"))));
        assert!(!is_known(Place::Alone, Stage::Running, gone(Some("08P01"))));
        assert!(!is_known(Place::Alone, Stage::Done, gone(Some("57P01"))));
        assert!(is_known(Place::Inside, Stage::Done, gone(None)));
        assert!(!is_known(Place::Commit, Stage::Asked, gone(Some("57P01"))));
    }

    // [PRG-126]
    #[test]
    fn a_limit_is_only_told_when_the_statement_was_stopped() {
        let late = Case {
            late: Some(Duration::from_secs(2)),
            ..CASE
        };
        let stopped = Trouble::Refused(Box::new(error("57014", "canceling statement")));
        let timed = Problem::TimedOut("a statement took longer than 2s".into());
        assert_eq!(late.problem(Some(stopped)), timed);
        assert!(matches!(late.problem(None), Problem::ConnectionLost(_)));
        let inside = Case {
            place: Place::Inside,
            ..late
        };
        assert_eq!(inside.problem(None), timed);
        let commit = Case {
            place: Place::Commit,
            ..late
        };
        assert!(matches!(commit.problem(None), Problem::ConnectionLost(_)));
    }

    // [PRG-221]
    #[test]
    fn a_value_that_the_server_cannot_keep_is_told_apart() {
        for code in ["22001", "22003", "22008", "22021", "22P05"] {
            let refused = Trouble::Refused(Box::new(error(code, "too long")));
            let problem = CASE.problem(Some(refused));
            assert_eq!(problem, Problem::BadInput("too long".into()), "{code}");
        }
    }

    // [PRG-126]
    #[test]
    fn a_refusal_shows_the_place_and_the_hint() {
        let mut wrong = error("42703", "column \"names\" does not exist");
        wrong.position = Some(8);
        wrong.hint = Some("Perhaps you meant \"users.name\".".into());
        let Problem::Rejected { code, message } =
            CASE.problem(Some(Trouble::Refused(Box::new(wrong))))
        else {
            panic!("another problem");
        };
        assert_eq!(code, "42703");
        assert_eq!(
            message,
            "column \"names\" does not exist at `names from users`; perhaps you meant \"users.name\""
        );
        assert_eq!(shortened("a  b\n c"), "a b c");
        assert_eq!(
            shortened(&"abcdefghi ".repeat(9)),
            "abcdefghi abcdefghi abcdefghi .."
        );
    }

    // [PRG-126]
    #[test]
    fn a_message_does_not_repeat_a_value() {
        let hide = |message: &str, value: Value| without_values(message, &[value]);
        let text = |text: &str| Value::Text(text.into());
        assert_eq!(
            hide("invalid input for integer: \"secret-2\"", text("secret-2")),
            "invalid input for integer: \"...\""
        );
        assert_eq!(
            hide("the card 4111 is lost", Value::Whole(4111)),
            "the card ... is lost"
        );
        assert_eq!(hide("a \"a\" bad", text("a")), "a \"...\" bad");
        assert_eq!(hide("the username", text("name")), "the username");
        assert_eq!(hide("nothing", text("")), "nothing");
        for told in ["1.2345678e3", "1234.5678"] {
            let message = format!("\"{told}\" is out of range for type real");
            assert_eq!(
                hide(&message, Value::Float(1234.5678)),
                "\"...\" is out of range for type real"
            );
        }
        assert_eq!(
            hide("no number: \"2026-12-22\"", Value::Day(20_809)),
            "no number: \"...\""
        );
        let items = Value::Items(vec![text("x y"), Value::Whole(3)]);
        assert_eq!(
            hide("malformed array literal: \"{\"x y\",3}\"", items),
            "malformed array literal: \"...\""
        );
    }
}
