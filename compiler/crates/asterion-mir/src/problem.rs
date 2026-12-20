//! Why a program cannot be compiled for the native target.

use std::fmt;

/// Why a program cannot be compiled for the native target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// It uses something that the native target cannot compile yet.
    NotYet(Feature),
    /// Core is not as the compiler should have made it. This is a mistake in the compiler.
    Broken(&'static str),
}

/// A part of the language that the native target cannot compile yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Feature {
    /// Clauses of handlers for operations with type parameters (EFF-02).
    Handlers,
    /// Clauses that do something after `resume` (EFF-12).
    ResumeLater,
    /// `return`, `break`, or `continue` out of the code of a `handle` whose clauses go on after
    /// `resume`, which runs as a function of its own.
    LeavingHandle,
    /// A `handle` or `try` around a call whose effects have a row variable, which has to keep the
    /// effects of the variable apart from those that the `handle` catches (EFF-30).
    HiddenEffects,
    /// An effect of the system other than `Console`, or an operation of `Console`.
    SystemEffect(String),
    /// An effect whose key depends on a type parameter.
    EffectOfTypeParameter,
    /// A built-in function.
    BuiltIn(String),
    /// A type that an implementation chooses (TYP-34).
    AssociatedType,
    /// An object with more than 64 fields.
    LargeObject,
    /// A closure that uses a variable from outside that can change (MODE-20).
    SharedVariable,
    /// Evidence of a trait that the own implementation requires (TYP-36).
    RequiredTrait,
    /// Foreign code (FFI-01).
    ForeignCode,
    /// Values outside of functions that need effects.
    Program,
    /// The text of a failure that ends `main`, given by a function of a trait (MOD-23).
    TraitFailureText,
    /// The text of a failure of a type that ends a test (MOD-23).
    FailureText(String),
}

impl fmt::Display for Problem {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::NotYet(feature) => {
                write!(formatter, "not yet on the native target: {feature}")
            }
            Problem::Broken(what) => write!(formatter, "the compiler made a mistake: {what}"),
        }
    }
}

impl fmt::Display for Feature {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            Feature::Handlers => "clauses of operations with type parameters",
            Feature::ResumeLater => "clauses that do something after `resume`",
            Feature::LeavingHandle => {
                "`return`, `break`, or `continue` out of a `handle` whose clauses go on after `resume`"
            }
            Feature::HiddenEffects => "`handle` around calls whose effects have a row variable",
            Feature::SystemEffect(name) => return write!(formatter, "the effect `{name}`"),
            Feature::EffectOfTypeParameter => "effects whose type depends on a type parameter",
            Feature::BuiltIn(name) => return write!(formatter, "the built-in function `{name}`"),
            Feature::AssociatedType => "types that implementations choose",
            Feature::LargeObject => "values with more than 64 fields",
            Feature::SharedVariable => "closures that use variables that can change",
            Feature::RequiredTrait => "traits that other traits require",
            Feature::ForeignCode => "foreign code",
            Feature::Program => "this kind of program",
            Feature::TraitFailureText => "failures of `main` whose text a trait gives",
            Feature::FailureText(ty) => {
                return write!(formatter, "failures of the type `{ty}` that end a test");
            }
        };
        formatter.write_str(text)
    }
}

/// The result of a step that can fail.
pub(crate) type Lowered<T> = Result<T, Problem>;
