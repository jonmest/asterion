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
    /// Handlers that the program writes (EFF-11).
    Handlers,
    /// `try` (EFF-19).
    Try,
    /// `defer` (EXP-33).
    Defer,
    /// An effect of the system other than `Console`, or an operation of `Console`.
    SystemEffect(String),
    /// Effects that a row variable stands for (EFF-30).
    RowVariables,
    /// An effect whose key depends on a type parameter.
    EffectOfTypeParameter,
    /// A built-in function.
    BuiltIn(String),
    /// An implementation with type parameters, or with functions from other implementations.
    GenericImplementation,
    /// A function of a trait with type parameters of its own.
    GenericTraitFunction,
    /// A type that an implementation chooses (TYP-34).
    AssociatedType,
    /// An object with more than 64 fields.
    LargeObject,
    /// A pattern for the elements of an array.
    ArrayPattern,
    /// Patterns with `|` that give values names.
    NamesInAlternatives,
    /// Lists written out (TYP-60).
    ListLiteral,
    /// A closure that uses a variable from outside that can change (MODE-20).
    SharedVariable,
    /// Traits that other traits require (TYP-36).
    RequiredTrait,
    /// Foreign code (FFI-01).
    ForeignCode,
    /// Values outside of functions that need effects.
    Program,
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
            Feature::Handlers => "handlers",
            Feature::Try => "`try`",
            Feature::Defer => "`defer`",
            Feature::SystemEffect(name) => return write!(formatter, "the effect `{name}`"),
            Feature::RowVariables => "effects of a row variable",
            Feature::EffectOfTypeParameter => "effects whose type depends on a type parameter",
            Feature::BuiltIn(name) => return write!(formatter, "the built-in function `{name}`"),
            Feature::GenericImplementation => "implementations with type parameters",
            Feature::GenericTraitFunction => "functions of traits with type parameters",
            Feature::AssociatedType => "types that implementations choose",
            Feature::LargeObject => "values with more than 64 fields",
            Feature::ArrayPattern => "patterns of arrays",
            Feature::NamesInAlternatives => "patterns with `|` that give values names",
            Feature::ListLiteral => "lists",
            Feature::SharedVariable => "closures that use variables that can change",
            Feature::RequiredTrait => "traits that other traits require",
            Feature::ForeignCode => "foreign code",
            Feature::Program => "this kind of program",
        };
        formatter.write_str(text)
    }
}

/// The result of a step that can fail.
pub(crate) type Lowered<T> = Result<T, Problem>;
