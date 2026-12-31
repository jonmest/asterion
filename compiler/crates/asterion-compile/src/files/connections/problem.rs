//! Why no file can be made for an effect (PRG-25).

use std::fmt::{self, Display, Formatter};

use asterion_diag::{Location, Report};
use asterion_span::{Span, TextRange};
use asterion_spec::SpecRule;

/// What keeps an effect from being an API, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Problem {
    pub(crate) range: TextRange,
    pub(crate) kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kind {
    /// `api` is not `remote.api("..", version: "..", ..)`.
    OtherForm,
    /// The file has no effect.
    NoEffect,
    /// The file has several effects, with their names.
    Effects(Vec<String>),
    /// The effect is in the file that passes on the names of the others, or in that of `main`.
    Imported {
        effect: String,
        file: String,
        own: String,
    },
    /// The file is called like a module that the made one needs.
    Name(String),
    /// The effect or an operation has type parameters.
    Generic {
        name: String,
        parameters: Vec<String>,
    },
    /// `reads` names something that is no operation of the effect.
    UnknownRead {
        name: String,
        effect: String,
        operations: Vec<String>,
    },
    /// An operation that no other program can answer.
    Operation { name: String, why: Why },
    /// A parameter that cannot be sent.
    Parameter { name: String, why: Unsent },
}

/// What keeps an operation from being answered by another program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Why {
    /// It does not say that a call can fail. It gives `result`.
    CannotFail { result: String },
    /// It has a failure of its own.
    OtherFailure { failure: String, result: String },
    /// It has an effect that no other program can use.
    OtherEffect(String),
    /// It gives a feed with something around it.
    FeedInside { result: String, feed: String },
}

/// What keeps a parameter from being sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unsent {
    /// It has a mode, such as `local`.
    Mode(String),
    Function,
    Feed,
}

impl Problem {
    pub(crate) fn report(&self, place: Span) -> Report {
        Report::new(
            SpecRule::PRG_25,
            Location::Text(place),
            self.kind.to_string(),
        )
    }
}

impl Display for Kind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::OtherForm => f.write_str(
                "`asterion api write` reads the path, the version, and `reads` from the code without running it, \
                 so write them as text: `let api: Api = remote.api(\"/api/notes\", version: \"1\")`",
            ),
            Self::NoEffect => f.write_str(
                "this file has an `api` but no effect: move `api` to the file with the effect",
            ),
            Self::Effects(names) => write!(
                f,
                "this file has the effects {}, but an `api` is for one effect: move the others to \
                 another file",
                list(names)
            ),
            Self::Imported { effect, file, own } => write!(
                f,
                "an effect with an `api` cannot be in `{file}`: move `{effect}`, its types, and `api` to \
                 a file of their own, such as `{own}.ast`"
            ),
            Self::Name(name) => write!(
                f,
                "a file with an `api` cannot be called `{name}.ast`, because `asterion api write` imports \
                 `{name}` of the standard library beside it: rename the file"
            ),
            Self::Generic { name, parameters } => write!(
                f,
                "`{name}` has type parameters ({}), but the other program needs to know the types: \
                 replace them with types such as `String`",
                list(parameters)
            ),
            Self::UnknownRead {
                name,
                effect,
                operations,
            } => write!(
                f,
                "`{effect}` has no operation `{name}`: it has {}",
                list(operations)
            ),
            Self::Operation { name, why } => why.write(name, f),
            Self::Parameter { name, why } => match why {
                Unsent::Mode(mode) => write!(
                    f,
                    "`{name}` is `{mode}`, but a value that is sent to another program is copied: remove \
                     `{mode}`"
                ),
                Unsent::Function => write!(
                    f,
                    "`{name}` is a function, which cannot be sent to another program: send the data \
                     that it needs"
                ),
                Unsent::Feed => write!(
                    f,
                    "`{name}` is a `Feed`, but only a result can be one: send an `Array`"
                ),
            },
        }
    }
}

impl Why {
    /// Writes the message about the operation `name`.
    fn write(&self, name: &str, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::CannotFail { result } => write!(
                f,
                "`{name}` can be answered by another program, so a call can fail: write \
                 `-> {result} does Fail[CallProblem]`"
            ),
            Self::OtherFailure { failure, result } => write!(
                f,
                "a call of another program can only fail with `CallProblem`, so return the `{failure}`: \
                 write `-> Result[{result}, {failure}] does Fail[CallProblem]`"
            ),
            Self::OtherEffect(effect) => write!(
                f,
                "`{name}` runs in another program, which cannot use `{effect}` of this program: remove \
                 `{effect}`"
            ),
            Self::FeedInside { result, feed } => write!(
                f,
                "`{name}` returns `{result}`, but a `Feed` must be the whole result: write `-> {feed} \
                 does Fail[CallProblem]`"
            ),
        }
    }
}

/// Names in a sentence, such as `` `left` and `take` ``.
fn list(names: &[String]) -> String {
    let quoted: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        None => "none".to_owned(),
        Some((only, [])) => only.clone(),
        Some((end, before)) => format!("{} and {end}", before.join(", ")),
    }
}
