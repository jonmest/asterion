//! Programs in Core.
//!
//! Everything is evaluated in the order in which it is listed (EXP-03). Code has no places (ARC-03).

use std::fmt::{self, Display, Formatter};

use asterion_span::{Arena, ArenaIndex, ItemId};

use crate::built_in::{Arithmetic, BuiltIn, Comparison};
use crate::calls::{Places, Point};
use crate::foreign::Foreign;
use crate::in_place::Holds;
use crate::pattern::Pattern;
use crate::traits::{Evidence, Implementation, Need, Trait, Used};
use crate::ty::{Declared, Fixed, Float, Integer, Number, Ty};

/// An expression in a [`Body`].
pub type ExprId = ArenaIndex<Expr>;
/// A pattern in a [`Body`].
pub type PatternId = ArenaIndex<Pattern>;
/// A variable in a [`Body`].
pub type VariableId = ArenaIndex<Variable>;

/// A whole program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// All functions, in the order of the files and of the code in them.
    pub functions: Vec<Function>,
    /// The values outside of functions, each one after those that its code needs (PRG-04). Its code
    /// is the function with the same ID, without parameters and effects, which runs once at the start.
    pub values: Vec<ItemId>,
    /// All functions of foreign code, in the same order.
    pub foreign: Vec<Foreign>,
    /// All traits, in the same order.
    pub traits: Vec<Trait>,
    /// All implementations, in the same order.
    pub implementations: Vec<Implementation>,
    /// All tests, in the same order.
    pub tests: Vec<Test>,
    /// How the program starts. `None` if it is a library.
    pub main: Option<Start>,
    /// The standard effect `Async` from `std/async`, if the program was compiled with it (EFF-20).
    pub async_effect: Option<ItemId>,
    /// The system effects whose real handler in `main` waits (PRG-11, PRG-13, PRG-16).
    pub waiting_effects: Vec<ItemId>,
    /// What the declarations say about types, for targets that lay out values in memory.
    pub declared: Declared,
    /// Where the code notes that it was reached, if it was compiled for that (CMD-03).
    pub points: Vec<Point>,
}

/// How a program starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The function `main`. It has no parameters and returns `Unit`. Its only effects are `Fail` and
    /// those of the system (PRG-03).
    pub function: ItemId,
    /// The failures that can end the program.
    pub failures: Vec<Failure>,
}

/// A failure that can end the program or a test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// The effect, such as `Fail[String]`.
    pub effect: Ty,
    /// The function that writes the failure as text (PRG-05, MOD-23).
    pub text: Used,
}

/// A function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// What calls refer to.
    pub id: ItemId,
    /// Its name, which a function in another module can share.
    pub name: String,
    /// The names of its type parameters. Those of the trait or implementation around it come first.
    pub type_parameters: Vec<String>,
    /// How many of them come from around it. In a trait, that is only `Self`.
    pub outer: usize,
    /// What its type parameters have to implement, in their order. Calls have evidence for each.
    pub needs: Vec<Need>,
    /// The types that the bounds of its type parameters fix (TYP-34).
    pub fixed: Vec<Fixed>,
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
    /// The failures that can end it and that can be written as text.
    pub failures: Vec<Failure>,
}

/// The code of a function or test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    /// All expressions.
    pub expressions: Arena<Expr>,
    /// All patterns.
    pub patterns: Arena<Pattern>,
    /// All variables.
    pub variables: Arena<Variable>,
    /// The variables that are parameters.
    pub parameters: Vec<VariableId>,
    /// Its effects, which are a `Row`. The caller provides a handler for each.
    pub effects: Ty,
    /// The result.
    pub value: ExprId,
    /// Where its calls are in the code (MODE-42).
    pub places: Places,
}

/// A variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// Its name, which another variable can share.
    pub name: String,
    /// Its type.
    pub ty: Ty,
    /// Whether [`Expr::Assign`] can change it, also in a closure, so that a call can change it.
    pub is_mutable: bool,
    /// What a target may keep for it.
    pub holds: Holds,
}

/// The number of a loop in a [`Body`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoopId(pub usize);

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
    /// The first arm whose pattern fits the value, and whose condition holds. There always is one.
    Match {
        /// What the patterns are compared with.
        value: ExprId,
        /// The arms.
        arms: Box<[Arm]>,
    },
    /// Calls a function with one argument for each of its parameters.
    Call {
        /// The function.
        used: Used,
        /// The arguments, in the order of the parameters.
        arguments: Box<[ExprId]>,
        /// Its effects.
        effects: Effects,
    },
    /// Calls a value that is a function.
    Apply {
        /// The value.
        function: ExprId,
        /// The arguments.
        arguments: Box<[ExprId]>,
        /// Its effects.
        effects: Effects,
    },
    /// A declared function as a value.
    Function(Used),
    /// A value outside of functions.
    Value(ItemId),
    /// A function without a name, which can use the variables around it.
    Closure {
        /// Its parameters.
        parameters: Box<[VariableId]>,
        /// Its effects, which are a `Row`. Whoever calls it provides a handler for each.
        effects: Ty,
        /// Its result.
        value: ExprId,
    },
    /// Creates a tuple with two or more elements.
    Tuple(Box<[ExprId]>),
    /// Creates a record or a variant.
    Create {
        /// Its type.
        ty: Ty,
        /// The name of the variant, if the type is a sum type.
        variant: Option<String>,
        /// What it contains. All fields are there, in the order of the code.
        fields: Box<[Field]>,
    },
    /// Creates an array.
    Array {
        /// Its type.
        ty: Ty,
        /// Its elements.
        elements: Box<[ExprId]>,
    },
    /// Creates a list. It consists of the variants of `List` in the prelude: `Link` for each element,
    /// and `Empty` at the end.
    List {
        /// Its type.
        ty: Ty,
        /// The first elements.
        elements: Box<[ExprId]>,
        /// The list after them, if there is one.
        rest: Option<ExprId>,
    },
    /// Creates a value of an `opaque` type, which looks the same as what it wraps (MOD-16).
    Wrap {
        /// The `opaque` type.
        ty: Ty,
        /// What it wraps.
        value: ExprId,
    },
    /// An element of a tuple.
    Element {
        /// The tuple.
        value: ExprId,
        /// The position, counted from zero.
        position: usize,
    },
    /// A field of a record.
    Field {
        /// The record.
        value: ExprId,
        /// The name of the field.
        name: String,
    },
    /// Calculates with two numbers. With whole numbers, this panics if the result does not fit the
    /// type (TYP-43), or if the right one is zero in a division (TYP-44). The remainder of the
    /// smallest number and `-1` is zero, which a machine has to be told: its division fails there.
    Arithmetic {
        /// What is calculated.
        operator: Arithmetic,
        /// The type of both numbers and the result.
        ty: Number,
        /// The left number.
        left: ExprId,
        /// The right number.
        right: ExprId,
        /// Its file and line, for a panic (MODE-26). None in the standard library.
        place: Option<String>,
    },
    /// Changes the sign of a number. Panics if the result does not fit the type.
    Negate {
        /// The type of the number and the result.
        ty: Number,
        /// The number.
        operand: ExprId,
        /// Where this is in the code of the program, as for `Arithmetic`.
        place: Option<String>,
    },
    /// Compares two values of the same type. `<` and the others work only for numbers, characters, and
    /// text. `NaN` equals itself and is greater than all other numbers (TYP-47). Text is in the order
    /// of its Unicode scalar values, and before all longer text that starts with it (TYP-49).
    Compare {
        /// What has to hold.
        operator: Comparison,
        /// The type of both values: a number, `Char`, `Bool`, `String`, or `Unit`. Text is equal if it
        /// consists of the same Unicode scalar values (TYP-49).
        ty: Ty,
        /// The left value.
        left: ExprId,
        /// The right value.
        right: ExprId,
    },
    /// The opposite of a `Bool`.
    Not(ExprId),
    /// The text of a number, `Char`, or `Bool` (TYP-50).
    Text {
        /// The type of the value.
        ty: Ty,
        /// The value.
        value: ExprId,
    },
    /// Calls a function that every target has itself.
    BuiltIn {
        /// The function.
        function: BuiltIn,
        /// The arguments, in the order of the parameters.
        arguments: Box<[ExprId]>,
        /// Its effects, empty for pure built-in functions.
        effects: Effects,
    },
    /// Puts several texts together, from left to right.
    Join(Box<[ExprId]>),
    /// Asks the handler of an effect to do something (EFF-03). If the operation can fail, the answer
    /// is a `Result` (EFF-44).
    Perform {
        /// The name of the operation.
        operation: String,
        /// What the type parameters of the operation itself stand for (EFF-02).
        types: Box<[Ty]>,
        /// How they implement what they have to, in their order. The handler gets it before the
        /// arguments.
        evidence: Box<[Evidence]>,
        /// The arguments, in the order of the parameters.
        arguments: Box<[ExprId]>,
        /// The effect, which is the only one in the row.
        effects: Effects,
    },
    /// Handles the effects of some code (EFF-11).
    Handle {
        /// One handler for each effect. Only the code in `value` uses them.
        handlers: Box<[Handler]>,
        /// The code.
        value: ExprId,
        /// What happens with its value if no clause stops it. Otherwise, that is the result.
        on_return: Option<Return>,
        /// The type of the whole `Handle`, which `resume` gives back in a clause. If the code
        /// never ends (its type is `Never`), only the clauses give the result, so this is the only
        /// place that has it.
        result: Ty,
    },
    /// Continues the code that waits for the answer of an operation (EFF-12), only directly in the
    /// clause for it. The value is the result of the whole `Handle`.
    Resume(ExprId),
    /// Runs this code when the block ends, however it ends except by a panic (EXP-33). The code that
    /// was deferred last runs first. This is only the value of a step whose pattern is `Any`.
    Defer {
        /// The code.
        value: ExprId,
        /// What happens if a handler further out stops the code, as a failure in it does.
        stopped: Stopped,
    },
    /// Catches a failure. The result is `Ok` or `Err` (EFF-19).
    Try {
        /// The handler, whose type is the effect that it catches. Only the code in `value` uses it.
        handler: VariableId,
        /// What can fail.
        value: ExprId,
    },
    /// Gives a variable another value. The result is `()`.
    Assign {
        /// The variable.
        variable: VariableId,
        /// Its new value.
        value: ExprId,
    },
    /// Runs the same code again and again, until a `Break` ends it. The result is `()`.
    Loop {
        /// What `Break` and `Continue` refer to.
        id: LoopId,
        /// The code, whose value is ignored.
        body: ExprId,
    },
    /// Ends a loop around it. Like the other two ways to leave code, it runs what was deferred
    /// (EXP-33), and never leaves a closure, a clause of a handler, or deferred code.
    Break(LoopId),
    /// Starts the next round of a loop around it.
    Continue(LoopId),
    /// Ends the function, test, or closure with this result (EXP-22).
    Return(ExprId),
    /// Stops the program with a message.
    Panic(ExprId),
}

/// What happens if a handler further out stops deferred code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The program panics (EXP-36).
    Panic,
    /// Only the deferred code ends, and what ended the block goes on: closing a stream after a loop
    /// that did not come to its end (EXP-61).
    Ends,
    /// It goes on, in place of what ended the block: closing a stream after a loop, in a block of its
    /// own (EXP-61). As all deferred code, it is not cancelled (EFF-36).
    GoesOn,
}

impl Display for Stopped {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Panic => "",
            Self::Ends => " (which a handler can stop)",
            Self::GoesOn => " (which can fail)",
        })
    }
}

/// The effects of a call, and who handles them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Effects {
    /// The effects, which are a `Row`.
    pub row: Ty,
    /// What catches the failures of the call, for effects of the row. The handlers of all other
    /// effects come from the caller of the function or closure that contains the call.
    pub handlers: Box<[VariableId]>,
}

impl Effects {
    /// No effects.
    #[must_use]
    pub fn none() -> Self {
        Self {
            row: Ty::pure(),
            handlers: Box::default(),
        }
    }
}

/// Handles one effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handler {
    /// Stands for the handler in the code. Its type is the effect.
    pub variable: VariableId,
    /// One for each operation.
    pub clauses: Box<[Clause]>,
}

/// What a handler does for an operation. A clause that does not call `resume` stops the code, and
/// its value is the result of the whole `Handle` (EFF-13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clause {
    /// The name of the operation.
    pub operation: String,
    /// The names of the type parameters of the operation, which no other type parameter in the
    /// body has (EFF-02).
    pub type_parameters: Box<[String]>,
    /// The evidence that [`Expr::Perform`] passes, for what the type parameters of the operation have
    /// to implement. Each is a position after the needs of the function, which
    /// [`Evidence::Parameter`] in the clause refers to.
    pub evidence: Box<[usize]>,
    /// The trait of each of those needs, in the same order.
    pub traits: Box<[ItemId]>,
    /// The type parameter that each of those needs is for, as a position in `type_parameters`.
    pub owners: Box<[usize]>,
    /// The types that the bounds of the type parameters fix (TYP-34), written with their names.
    pub fixed: Box<[Fixed]>,
    /// The variables for its arguments.
    pub parameters: Box<[VariableId]>,
    /// The code. Its effects go to the handlers around the `Handle`.
    pub value: ExprId,
}

/// The `return` clause of a `Handle`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Return {
    /// The variable for the value of the code.
    pub parameter: VariableId,
    /// The result.
    pub value: ExprId,
}

/// A value that is written out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    /// A whole number, which fits the type.
    Integer(i128, Integer),
    /// A floating-point number, as digits that give exactly this value, such as `1.5` or `-2e-9`.
    Float(String, Float),
    /// A character.
    Char(char),
    /// `true` or `false`
    Bool(bool),
    /// Text.
    String(String),
    /// `()`
    Unit,
}

/// What a field of a new record or variant contains.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field {
    /// Its name. Fields without one are called `_0`, `_1`, and so on.
    pub name: String,
    /// Its value.
    pub value: ExprId,
}

/// A step in a block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The variables that keep the value or parts of it. The pattern always fits.
    pub pattern: PatternId,
    /// What is evaluated.
    pub value: ExprId,
}

/// A case of a `match`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arm {
    /// What the value is compared with.
    pub pattern: PatternId,
    /// What else has to hold. It can use the variables of the pattern.
    pub condition: Option<ExprId>,
    /// The result.
    pub value: ExprId,
}
