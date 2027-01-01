//! The code of functions, with every name resolved.
//!
//! Shorthand whose meaning does not depend on types is already written out: pipelines are calls,
//! `(x)` is `x`, and `f(from:)` is `f(from: from)`.

use asterion_diag::ErrorReported;
use asterion_span::{Arena, ArenaIndex, ItemId, NodeId, Symbol};

use crate::code::operators::{BinaryOperator, UnaryOperator};
use crate::code::pattern_tree::Pattern;
use crate::modules::names::{Constructor, Primitive};
use crate::source_map::Author;
use crate::types::{EffectRef, ParamId, Row, TypeId, TypeRef};

/// An expression in a [`Body`].
pub type ExprId = ArenaIndex<Located<Expr>>;
/// A pattern in a [`Body`].
pub type PatternId = ArenaIndex<Located<Pattern>>;
/// A local variable in a [`Body`].
pub type LocalId = ArenaIndex<Local>;

/// Something, and the node it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Located<T> {
    /// The thing itself.
    pub content: T,
    /// Its place.
    pub node: NodeId,
}

/// The code of a function, a constant, or a test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// All expressions.
    pub expressions: Arena<Located<Expr>>,
    /// All patterns.
    pub patterns: Arena<Located<Pattern>>,
    /// All types that are written in the code.
    pub types: Arena<Located<TypeRef>>,
    /// All local variables.
    pub locals: Arena<Local>,
    /// The parameters of the function.
    pub parameters: Vec<LocalId>,
    /// The result.
    pub value: ExprId,
    /// The calls without a gap after `|>`.
    pub piped: Vec<Piped>,
    /// Whether the parser found where the code ends. Otherwise only the parser reports something
    /// about it (ARC-02).
    pub is_whole: bool,
    /// Who wrote the code.
    pub author: Author,
}

/// The call `f(y)` in `x |> f(y)`, which has to give a function (EXP-10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piped {
    /// The call.
    pub call: ExprId,
    /// What it says if `x` should be an argument of it, such as `f(_, y)`, unless that is long.
    pub meant: Option<String>,
}

/// A local variable or parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    /// Its name.
    pub name: Symbol,
    /// Whether it can be changed.
    pub mutability: Mutability,
    /// Where it is declared.
    pub node: NodeId,
}

/// Whether a variable can be changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutability {
    /// It always keeps its first value.
    Fixed,
    /// It was declared with `mut`.
    Mutable,
}

/// What is before the dot in `Square.unit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FunctionOwner {
    /// A type that a module declares.
    Declared(ItemId),
    /// A type that is built into the language.
    Primitive(Primitive),
    /// `Array`
    Array,
    /// A type parameter.
    Param(ParamId),
    /// `Self` in an implementation.
    Own,
    /// A trait.
    Trait(ItemId),
}

/// An expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// Code with an error that was reported.
    Error(ErrorReported),
    /// A number, character, or `Bool`, or a string without `${ }`.
    Literal(Literal),
    /// A string with `${ }`.
    Text(Box<[TextPart]>),
    /// The text of a value in `"${order}"`, which `Display` produces (EXP-28).
    Display(ExprId),
    /// `sql"a ${x} b"`, which calls `sql(["a ", " b"], [x])` (EXP-29).
    Template {
        /// The function before the string.
        function: ExprId,
        /// The pieces of text, and the values between them.
        arguments: Box<[Argument]>,
    },
    /// A value in `sql"${id}"`. If the function names a trait for its values, the value goes through
    /// that of the trait (EXP-29).
    Embedded(ExprId),
    /// A local variable or parameter.
    Local(LocalId),
    /// A function declared with `fn`.
    Function(ItemId),
    /// A top-level `let`.
    Const(ItemId),
    /// `Some`, or `Email` for an `opaque` type that wraps another.
    Constructor(Constructor),
    /// `http.get`
    Operation {
        /// The effect.
        effect: ItemId,
        /// The name of the operation.
        name: Symbol,
    },
    /// `Square.unit`. The module of the type has this function, or a trait.
    FunctionOf {
        /// What is before the dot.
        of: FunctionOwner,
        /// The name of the function.
        name: Symbol,
    },
    /// `resume`
    Resume,
    /// `(a, b)`, or `()` without elements.
    Tuple(Box<[ExprId]>),
    /// `[a, b]` or `[a, ..rest]`
    List {
        /// The first elements.
        elements: Box<[ExprId]>,
        /// The list after `..`.
        rest: Option<ExprId>,
    },
    /// `Order { id: 1 }`
    Record {
        /// The type or variant.
        constructor: Constructor,
        /// The fields.
        fields: Box<[FieldValue]>,
    },
    /// `{ ..order, total: 5 }`
    Update {
        /// The record that is copied.
        base: ExprId,
        /// The fields that change.
        fields: Box<[FieldValue]>,
    },
    /// `{ let a = 1; a }`
    Block {
        /// The statements before the last expression.
        statements: Box<[Statement]>,
        /// The last expression, which is the value of the block.
        value: Option<ExprId>,
    },
    /// `if a { b } else { c }`
    If {
        /// The condition.
        condition: ExprId,
        /// The block after the condition.
        then: ExprId,
        /// The block after `else`.
        otherwise: Option<ExprId>,
    },
    /// `if let a = b { c } else { d }`
    IfLet {
        /// What the value is compared with.
        pattern: PatternId,
        /// The value.
        value: ExprId,
        /// The block after the condition.
        then: ExprId,
        /// The block after `else`.
        otherwise: Option<ExprId>,
    },
    /// `match a { b => c }`
    Match {
        /// The value.
        value: ExprId,
        /// The arms, of which the first that fits is used.
        arms: Box<[Arm]>,
    },
    /// `handle a { E.op(b) => c }`
    Handle {
        /// The code whose effects are handled.
        value: ExprId,
        /// The clauses for operations.
        clauses: Box<[Clause]>,
        /// The `return` clause.
        on_return: Option<ReturnClause>,
    },
    /// `for a: A in b { c }`
    For {
        /// The variable for each item.
        pattern: PatternId,
        /// The type of each item, if it is written.
        annotation: Option<TypeId>,
        /// The items.
        items: ExprId,
        /// The block.
        body: ExprId,
    },
    /// `while a { b }`
    While {
        /// The condition.
        condition: ExprId,
        /// The block.
        body: ExprId,
    },
    /// `while let a = b { c }`
    WhileLet {
        /// What the value is compared with.
        pattern: PatternId,
        /// The value.
        value: ExprId,
        /// The block.
        body: ExprId,
    },
    /// `fn(x) x + 1`
    Closure(Box<Closure>),
    /// `return a`
    Return(Option<ExprId>),
    /// `stop a`
    Stop(Option<ExprId>),
    /// `break`
    Break,
    /// `continue`
    Continue,
    /// `a + b`
    Binary {
        /// The operator.
        operator: BinaryOperator,
        /// The left side.
        left: ExprId,
        /// The right side.
        right: ExprId,
    },
    /// `-a`
    Unary {
        /// The operator.
        operator: UnaryOperator,
        /// The value after it.
        operand: ExprId,
    },
    /// `a.b`
    Field {
        /// The record.
        value: ExprId,
        /// The name of the field.
        name: Symbol,
    },
    /// `.pool.size` (EXP-67)
    NamedField(NamedField),
    /// `a.0`
    Element {
        /// The tuple.
        value: ExprId,
        /// The position, counted from zero.
        position: u32,
    },
    /// `f(a)`
    Call {
        /// The function.
        function: ExprId,
        /// What is passed to it.
        arguments: Box<[Argument]>,
    },
    /// `a.f(b)`
    MethodCall {
        /// The value before the dot.
        receiver: ExprId,
        /// The name of the function.
        name: Symbol,
        /// The other arguments.
        arguments: Box<[Argument]>,
    },
    /// `a[b]`
    Index {
        /// The array.
        value: ExprId,
        /// The position.
        position: ExprId,
    },
    /// `a?`. Around the call of a `with`, it is about the function that is called, and not about the
    /// rest of the block (EXP-51).
    Question(ExprId),
    /// The value that the place of an assignment has before it: `a` in the `a + b` that `a += b`
    /// assigns to `a` (EXP-54).
    Current(ExprId),
    /// `a = b`
    Assign {
        /// What is changed.
        place: ExprId,
        /// The new value.
        value: ExprId,
    },
}

/// The names in `.pool.size`, and the value that they stand for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedField {
    /// The names, from the outside in.
    pub parts: Box<[NamedPart]>,
    /// Whether the name after the last dot is missing. Otherwise there is at least one.
    pub missing: Option<ErrorReported>,
    /// The value, which reads and replaces the field. There is none in a program in which nothing takes
    /// a field: then the module of the type is not a part of it.
    pub value: Option<ExprId>,
}

/// A name in `.pool.size`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NamedPart {
    /// The name.
    pub name: Symbol,
    /// Its place.
    pub node: NodeId,
}

/// A value that is written out in the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Literal {
    /// A whole number.
    Integer {
        /// The number, without a minus sign.
        value: u64,
        /// The type after it, as in `5u8`.
        suffix: Option<Primitive>,
    },
    /// A number with a fraction or exponent.
    Float {
        /// The number without underscores and suffix.
        digits: Symbol,
        /// The type after it, as in `1.5f32`.
        suffix: Option<Primitive>,
    },
    /// A character.
    Char(char),
    /// A string, with all escapes replaced.
    String(Symbol),
    /// `true` or `false`
    Bool(bool),
}

/// A piece of a string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextPart {
    /// Text, with all escapes replaced.
    Fixed(Symbol),
    /// The expression in `${ }`.
    Value(ExprId),
}

/// `total: 5` in a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldValue {
    /// The name of the field.
    pub name: Symbol,
    /// Its value.
    pub value: ExprId,
    /// Its place.
    pub node: NodeId,
}

/// A part of a block before its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Statement {
    /// `let a: T = b` or `let a: T = b else { c }`
    Let {
        /// The variables.
        pattern: PatternId,
        /// The type, if there is one.
        annotation: Option<TypeId>,
        /// The value.
        value: ExprId,
        /// The block after `else`, for a value that the pattern does not fit.
        otherwise: Option<ExprId>,
    },
    /// `defer a`
    Defer(ExprId),
    /// An expression or assignment.
    Expression(ExprId),
}

/// `a if b => c`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arm {
    /// What the value is compared with.
    pub pattern: PatternId,
    /// The condition after `if`.
    pub guard: Option<ExprId>,
    /// The result.
    pub value: ExprId,
}

/// What the value of a clause is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClauseForm {
    /// The answer to the operation (EFF-12).
    Answers,
    /// The value of the `handle`, because the clause goes on after a `resume` (EFF-14).
    GoesOn,
}

/// `http.get(url) => a`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    /// The effect, unless there is no such effect.
    pub effect: Result<EffectRef, ErrorReported>,
    /// The name of the operation.
    pub operation: Symbol,
    /// What its arguments are compared with.
    pub parameters: Box<[PatternId]>,
    /// The code that handles it.
    pub value: ExprId,
    /// What the value of that code is.
    pub form: ClauseForm,
    /// Its place.
    pub node: NodeId,
}

/// `return a => b` in a handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReturnClause {
    /// What the value of the handled code is compared with.
    pub pattern: PatternId,
    /// The code.
    pub value: ExprId,
}

/// `fn(a, b: T) -> U { c }`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Closure {
    /// The parameters.
    pub parameters: Vec<ClosureParameter>,
    /// The result type, if it is written.
    pub result: Option<TypeId>,
    /// The effects, if they are written.
    pub effects: Option<Row>,
    /// The code.
    pub value: ExprId,
    /// How it is written.
    pub form: ClosureForm,
}

/// How a closure is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClosureForm {
    /// `fn(a) b`
    Fn,
    /// `{ b }` after a call, which passes it as the last argument (EXP-50).
    BlockAfterCall,
    /// The code after `with` in its block, which `with` passes as the last argument (EXP-51).
    With,
    /// `f(_, a)`, a call that waits for one argument (EXP-11). What is worked out before it is in
    /// the statements of a block around the closure.
    Gap,
}

/// `b: T` in front of the code of a closure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosureParameter {
    /// The variable, or what the argument is taken apart into.
    pub pattern: PatternId,
    /// The type, if it is written.
    pub annotation: Option<TypeId>,
}

/// `from: a` in a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Argument {
    /// The name of the parameter, if it is written.
    pub label: Option<Symbol>,
    /// The value.
    pub value: ExprId,
    /// Its place.
    pub node: NodeId,
}
