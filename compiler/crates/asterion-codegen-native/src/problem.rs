//! Why machine code could not be made.

use std::fmt;

/// Why machine code could not be made. Each is a mistake in the compiler, not in the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// Cranelift refused the code of a function.
    Refused {
        /// The name of the function.
        function: String,
        /// What Cranelift said.
        message: String,
    },
    /// MIR is not as the lowering should have made it.
    Broken(&'static str),
    /// The machine code needs a kind of relocation that the image does not have.
    Relocation(String),
    /// The program is larger than an image can be.
    TooLarge,
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Refused { function, message } => {
                write!(formatter, "Cranelift refused `{function}`: {message}")
            }
            Problem::Broken(what) => write!(formatter, "MIR is broken: {what}"),
            Problem::Relocation(kind) => write!(formatter, "a relocation of the kind {kind}"),
            Problem::TooLarge => formatter.write_str("the program is too large"),
        }
    }
}

/// The result of a step that can fail.
pub(crate) type Made<T> = Result<T, Problem>;

/// The error for a number that does not fit.
pub(crate) fn too_large<T>(_: T) -> Problem {
    Problem::TooLarge
}
