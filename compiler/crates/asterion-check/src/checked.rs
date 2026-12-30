//! What the checker found out about the code of a declaration.

use asterion_resolve::{DefaultValue, ExprId, Generic, LocalId, ParamId, PatternId};
use asterion_span::{ItemId, NodeId, Symbol, UnorderedMap};

use crate::types::ty::{TyId, Types};

/// What the checker found out about the code of a declaration.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    /// The types that everything below refers to.
    pub types: Types,
    /// The type of each expression.
    pub expressions: UnorderedMap<ExprId, TyId>,
    /// The type of the value that each pattern is compared with.
    pub patterns: UnorderedMap<PatternId, TyId>,
    /// The type of each local variable.
    pub locals: UnorderedMap<LocalId, TyId>,
    /// What is created by names such as `Some`, and by `Order { ... }`.
    pub created: UnorderedMap<ExprId, Creator>,
    /// What patterns such as `Some(_)` look for.
    pub expected: UnorderedMap<PatternId, Creator>,
    /// The functions that are used, by the name or the method call that refers to them.
    pub functions: UnorderedMap<ExprId, Use>,
    /// For each call, which parameter each of its arguments is for, counted from zero. The value
    /// before the dot of a method call is not listed.
    pub arguments: UnorderedMap<ExprId, Box<[usize]>>,
    /// For each call that leaves out parameters with a default value, those parameters (EXP-08).
    pub defaults: UnorderedMap<ExprId, Box<[Defaulted]>>,
    /// The effects of calls and of `?`, unless they have none.
    pub effects: UnorderedMap<ExprId, TyId>,
    /// For each call that gives a `Result` because its function can fail, that effect (EFF-19).
    pub caught: UnorderedMap<ExprId, TyId>,
    /// For each `for`, the type of what gives the next element. `functions` has that function.
    pub rounds: UnorderedMap<ExprId, TyId>,
    /// For each `for` through a stream, the function that closes it, which has the same type
    /// arguments (EXP-61).
    pub closing: UnorderedMap<ExprId, ItemId>,
    /// For each `handle`, the effect of each clause, with its type arguments.
    pub handled: UnorderedMap<ExprId, Box<[TyId]>>,
    /// Functions whose effects contain a type parameter, where other effects are allowed as well:
    /// the type that is expected there.
    pub widened: UnorderedMap<ExprId, TyId>,
    /// For each field such as `.pool.size`, the record of each of its names, and the type of the last
    /// one, as far as there are such fields (EXP-67).
    pub records: UnorderedMap<ExprId, Box<[TyId]>>,
    /// For each operation with type parameters of its own, by the name such as `Store.put`.
    pub performed: UnorderedMap<ExprId, Performed>,
    /// The type parameters of the clauses for such operations. Their positions come after those of
    /// the declaration.
    pub clause_types: Vec<ClauseTypes>,
    /// The types that the bounds of those type parameters fix.
    pub clause_fixed: Vec<ClauseFixing>,
    /// The effects that the whole code can have.
    pub row: Option<TyId>,
    /// The entries of `functions` in the order of the code.
    pub uses: Vec<Use>,
    /// The calls of `echo` at the end of a block that has no value (PRG-77).
    pub dropped: Vec<ExprId>,
    /// The tasks at the end of code without a value, which nobody looks at (EXP-63).
    pub alone: Vec<ExprId>,
    /// Where the code uses `echo` and `todo` or has a hole, which no program that is built does (PRG-77).
    pub unfinished: Vec<Unfinished>,
    /// The top-level values that are used, in the order of the code.
    pub constants: Vec<ConstantUse>,
    /// The calls of `assert` and `panic` from the prelude whose message says where they are, by
    /// the call (MOD-23, MODE-26).
    pub placed: UnorderedMap<ExprId, Placed>,
    /// For an `assert` with `&&`: what it calls for each side after the first one, by the side (MOD-23).
    pub sides: UnorderedMap<ExprId, Placed>,
    /// For a test: the failures that can end it, whose types implement `Debug` or `Display`
    /// (MOD-23).
    pub failures: Vec<Failure>,
}

/// A failure that can leave `main` or a test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The effect, such as `Fail[String]`.
    pub effect: TyId,
    /// The function that writes the failure as text.
    pub text: Use,
}

/// A use of `echo` or `todo` of the prelude, or a hole (PRG-77).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unfinished {
    /// What it is.
    pub kind: UnfinishedKind,
    /// Its place.
    pub node: NodeId,
}

/// What shows that a program is not finished.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnfinishedKind {
    /// A use of the function with this name.
    Function(Symbol),
    /// A hole, which can have a name (TYP-18).
    Hole(Option<Symbol>),
}

/// What a call of `assert` or `panic` from the prelude calls in its place, so that the message of
/// the panic says where it is (MOD-23, MODE-26).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Placed {
    /// For `panic`: a function of the prelude that takes the place and the message.
    Panic(Use),
    /// For `assert`: a function of the prelude that takes the place and the code of the call, and
    /// panics. It is called when the condition is false.
    Assertion(Use),
    /// The same, where the condition is a comparison of two values whose type implements `Debug`.
    /// The function also takes the two values.
    Comparison(Use),
    /// The same in a test, where the condition is a question to a value whose type implements `Debug`, such as
    /// `page.shows("tea")`. The function also takes that value.
    Asked(Use),
    /// For a call of a function of the standard library that stops the program on behalf of its
    /// caller, such as `expect`: its twin, which takes the place before the other arguments. For a
    /// hole (TYP-18): the twin of `todo`, as if that was called there.
    Library(Use),
}

/// Where an operation with type parameters of its own is used (EFF-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Performed {
    /// What its own type parameters stand for.
    pub arguments: Box<[TyId]>,
    /// How they implement what they have to, in the order in which the type parameters and their
    /// bounds are written.
    pub evidence: Box<[Evidence]>,
}

/// The type parameters of an operation in a clause of `handle`. There, they stand for types that
/// are not known (EFF-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClauseTypes {
    /// The place of the clause.
    pub node: NodeId,
    /// The effect of the operation.
    pub effect: ItemId,
    /// The name of the operation.
    pub operation: Symbol,
    /// The position of the first one among the type parameters of the declaration.
    pub first: usize,
    /// The type parameters, without the types that their bounds fix.
    pub generics: Vec<Generic>,
}

/// A type that the bound of a type parameter of a clause fixes (EFF-02, TYP-34).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClauseFixing {
    /// The type parameter of the clause, as a type.
    pub of: TyId,
    /// Its position among the type parameters of the declaration.
    pub parameter: ParamId,
    /// The trait that has the type.
    pub by: ItemId,
    /// The name of the type.
    pub name: Symbol,
    /// What it is.
    pub ty: TyId,
}

/// What creates a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Creator {
    /// The type. It is never an alias.
    pub item: ItemId,
    /// The variant, if it is a sum type.
    pub variant: Option<Symbol>,
}

impl Placed {
    /// The function that is called.
    #[must_use]
    pub fn function(&self) -> &Use {
        let (Self::Panic(used)
        | Self::Assertion(used)
        | Self::Comparison(used)
        | Self::Asked(used)
        | Self::Library(used)) = self;
        used
    }

    pub(crate) fn function_mut(&mut self) -> &mut Use {
        let (Self::Panic(used)
        | Self::Assertion(used)
        | Self::Comparison(used)
        | Self::Asked(used)
        | Self::Library(used)) = self;
        used
    }
}

/// A place where a top-level value is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstantUse {
    /// The value.
    pub item: ItemId,
    /// The place.
    pub node: NodeId,
}

/// A place where a function is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    /// The function.
    pub item: ItemId,
    /// What its type parameters stand for.
    pub arguments: Box<[TyId]>,
    /// How these types implement the traits that the function asks for, in the order in which its
    /// type parameters and their bounds are written. `NoFail` is left out.
    pub evidence: Box<[Evidence]>,
    /// The place.
    pub node: NodeId,
}

/// How a type implements a trait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Evidence {
    /// It is a type parameter with a bound.
    Parameter {
        /// The type parameter.
        parameter: ParamId,
        /// The trait in the bound, and the traits that lead from there to the one that is needed,
        /// because each of them requires the next.
        path: Box<[ItemId]>,
    },
    /// There is an implementation.
    Implementation {
        /// The implementation.
        item: ItemId,
        /// What its type parameters stand for.
        arguments: Box<[TyId]>,
        /// How these types implement the traits that it asks for.
        evidence: Box<[Evidence]>,
    },
    /// This is not known because of an error, which was reported.
    Error,
}

/// A parameter that a call leaves out, which gets its default value (EXP-08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Defaulted {
    /// Where the parameter is, counted from zero.
    pub position: usize,
    /// Its default value.
    pub value: DefaultValue,
    /// Its type at this call.
    pub ty: TyId,
    /// For a text with a tag, the type of the values that the function of the tag takes.
    pub values: Option<TyId>,
}
