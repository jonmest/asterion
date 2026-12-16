//! Programs in Core.
//!
//! Everything is evaluated in the order in which it is listed (EXP-03). Nothing contains a place in
//! the source text (ARC-03).

use asterion_span::{Arena, ArenaIndex, ItemId};

use crate::ty::{Integer, Ty};

/// An expression in a [`Body`].
pub type ExprId = ArenaIndex<Expr>;
/// A variable in a [`Body`].
pub type VariableId = ArenaIndex<Variable>;

/// A whole program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// All functions, in the order of the files and of the code in them.
    pub functions: Vec<Function>,
    /// All tests, in the same order.
    pub tests: Vec<Test>,
}

/// A function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// What calls refer to.
    pub id: ItemId,
    /// Its name, which a function in another module can share.
    pub name: String,
    /// Its code.
    pub body: Body,
}

/// A test (MOD-22).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    /// The module that contains it.
    pub module: String,
    /// The text after `test`.
    pub name: String,
    /// Its code, which has no parameters.
    pub body: Body,
}

/// The code of a function or test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// All expressions.
    pub expressions: Arena<Expr>,
    /// All variables.
    pub variables: Arena<Variable>,
    /// The variables that are parameters.
    pub parameters: Vec<VariableId>,
    /// The result.
    pub value: ExprId,
}

/// A variable. It gets its value once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// Its name, which another variable can share.
    pub name: String,
    /// Its type.
    pub ty: Ty,
}

/// An expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    /// A value that is written out.
    Literal(Literal),
    /// The value of a variable.
    Variable(VariableId),
    /// Steps, and then a value.
    Block {
        /// What happens first.
        steps: Box<[Step]>,
        /// The value of the block.
        value: ExprId,
    },
    /// The first arm whose pattern fits the value. There always is one.
    Match {
        /// What the patterns are compared with.
        value: ExprId,
        /// The arms.
        arms: Box<[Arm]>,
    },
    /// Calls a function with one argument for each of its parameters.
    Call {
        /// The function.
        function: ItemId,
        /// The arguments, in the order of the parameters.
        arguments: Box<[ExprId]>,
    },
    /// Calculates with two numbers. Panics if the result does not fit the type (TYP-43), or if a
    /// number is divided by zero (TYP-44).
    Arithmetic {
        /// What is calculated.
        operator: Arithmetic,
        /// The type of both numbers and the result.
        ty: Integer,
        /// The left number.
        left: ExprId,
        /// The right number.
        right: ExprId,
    },
    /// Changes the sign of a number. Panics if the result does not fit the type.
    Negate {
        /// The type of the number and the result.
        ty: Integer,
        /// The number.
        operand: ExprId,
    },
    /// Compares two numbers of the same type, or two values of type `Bool`.
    Compare {
        /// What has to hold.
        operator: Comparison,
        /// The left value.
        left: ExprId,
        /// The right value.
        right: ExprId,
    },
    /// The opposite of a `Bool`.
    Not(ExprId),
    /// Stops the program with a message.
    Panic(ExprId),
}

/// A value that is written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    /// A whole number, which fits the type.
    Integer(i128, Integer),
    /// `true` or `false`
    Bool(bool),
    /// Text.
    String(String),
    /// `()`
    Unit,
}

/// A step in a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The variable that keeps the value, if there is one.
    pub variable: Option<VariableId>,
    /// What is evaluated.
    pub value: ExprId,
}

/// A case of a `match`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arm {
    /// What the value is compared with.
    pub pattern: Pattern,
    /// The result.
    pub value: ExprId,
}

/// What a value is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    /// `true` or `false`
    Bool(bool),
}

/// A calculation with two numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arithmetic {
    /// `+`
    Add,
    /// `-`
    Subtract,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `%`
    Remainder,
}

/// A comparison of two values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Comparison {
    /// `==`
    Equal,
    /// `!=`
    NotEqual,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
}
