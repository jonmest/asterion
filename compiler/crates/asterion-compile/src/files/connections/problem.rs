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
    Imported { file: String, own: String },
    /// The file is called like a module that the made one needs.
    Name(String),
    /// The effect or an operation has type parameters.
    Generic(String),
    /// `reads` names something that is no operation of the effect.
    UnknownRead {
        name: String,
        effect: String,
        operations: Vec<String>,
    },
    /// An operation that no other program can answer.
    Operation { name: String, why: Why },
    /// A parameter that cannot be sent.
    Parameter { name: String, what: &'static str },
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
    FeedInside,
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
                "the path and the version are read without running the program: write \
                 `let api: Api = remote.api(\"/api/notes\", version: \"1\")`, with texts and names \
                 of operations that stand there",
            ),
            Self::NoEffect => f.write_str(
                "`api` says where an effect is answered, and there is none in this file: put both \
                 into one file",
            ),
            Self::Effects(names) => write!(
                f,
                "`api` can belong to {}: give each effect a file of its own",
                list(names, "or to")
            ),
            Self::Imported { file, own } => write!(
                f,
                "what is made from this effect imports the file of the effect, and `{file}` imports what \
                 is made: put the effect, its types, and `api` into a file of their own, such as \
                 `{own}.ast`"
            ),
            Self::Name(name) => write!(
                f,
                "what is made from this file uses the module `{name}` of the standard library: give \
                 the file another name than `{name}.ast`"
            ),
            Self::Generic(name) => write!(
                f,
                "`{name}` has type parameters, and the other program has to know the types: write \
                 them out"
            ),
            Self::UnknownRead {
                name,
                effect,
                operations,
            } => write!(
                f,
                "`{effect}` has no operation `{name}`: it has {}",
                list(operations, "and")
            ),
            Self::Operation { name, why } => why.write(name, f),
            Self::Parameter { name, what } => {
                write!(
                    f,
                    "`{name}` cannot be sent to another program, because {what}"
                )
            }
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
                "a call of `{name}` fails only when it does not get through, and what the service says \
                 is its result: write `-> Result[{result}, {failure}] does Fail[CallProblem]`"
            ),
            Self::OtherEffect(effect) => write!(
                f,
                "`{name}` is answered by another program, which cannot use `{effect}` of this one: \
                 leave out `{effect}`"
            ),
            Self::FeedInside => write!(
                f,
                "`{name}` gives a feed inside of something else: a feed is the whole result, and what \
                 goes wrong before its first value is a `CallProblem`"
            ),
        }
    }
}

/// Names in a sentence, such as `` `left` and `take` ``.
fn list(names: &[String], last: &str) -> String {
    let quoted: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.split_last() {
        None => "none".to_owned(),
        Some((only, [])) => only.clone(),
        Some((end, before)) => format!("{} {last} {end}", before.join(", ")),
    }
}
