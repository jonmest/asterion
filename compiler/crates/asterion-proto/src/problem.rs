//! Why code cannot be made from `.proto` files.

use std::fmt::{self, Display, Formatter};

/// What is wrong with a `.proto` file, and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// The path of the file, as an import names it.
    pub path: String,
    /// The line, from 1 on, or 0 for the file as a whole.
    pub line: u32,
    /// What is wrong.
    pub kind: ProblemKind,
}

/// What is wrong with a `.proto` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProblemKind {
    /// A character that no token starts with.
    Character(char),
    /// A text, a number, or a comment that does not end or cannot be read.
    Unread(&'static str),
    /// Something else than what has to stand here.
    Expected {
        /// What has to stand here.
        wanted: &'static str,
        /// What stands here.
        found: String,
    },
    /// A `syntax` or `edition` that is not known.
    Syntax(String),
    /// An import that is in none of the folders.
    NoFile(String),
    /// Files that import each other.
    Circle(String),
    /// A name that nothing has.
    NoType(String),
    /// The name of something else where a type has to stand.
    NotAMessage(String),
    /// A name or a number that is given twice.
    Twice(String),
    /// A number that a field cannot have.
    Number(u32),
    /// The key of a map that cannot be one.
    Key(String),
    /// An `enum` of `proto3` that does not begin with 0, or an empty one.
    FirstValue(String),
    /// Messages, or types of maps, too deep inside of each other.
    Deep,
}

impl Display for Problem {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}: {}", self.path, self.kind)
        } else {
            write!(f, "{}:{}: {}", self.path, self.line, self.kind)
        }
    }
}

impl Display for ProblemKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Character(found) => write!(f, "`{found}` is not allowed here"),
            Self::Unread(what) => write!(f, "{what} cannot be read"),
            Self::Expected { wanted, found } => write!(f, "expected {wanted}, found {found}"),
            Self::Syntax(found) => write!(
                f,
                "`{found}` is not a known version of the format: write `syntax = \"proto3\"`, \
                 `syntax = \"proto2\"`, or `edition = \"2023\"`"
            ),
            Self::NoFile(path) => write!(f, "this imports the file `{path}`, which does not exist"),
            Self::Circle(path) => write!(f, "`{path}` imports itself, directly or through others"),
            Self::NoType(name) => write!(f, "there is no type `{name}`"),
            Self::NotAMessage(name) => write!(f, "`{name}` is not a message"),
            Self::Twice(name) => write!(f, "`{name}` is declared twice"),
            Self::Number(number) => write!(
                f,
                "a field cannot have the number {number}: use one from 1 to 536870911, but not \
                 from 19000 to 19999"
            ),
            Self::Key(name) => write!(
                f,
                "`{name}` cannot be the key of a map: only whole numbers, `bool`, and `string` can"
            ),
            Self::FirstValue(name) => {
                write!(f, "the first value of the enum `{name}` has to be 0")
            }
            Self::Deep => write!(f, "the messages in this file are nested too deeply"),
        }
    }
}
