//! MIR: code in which every intermediate result has a name, evaluation goes from top to bottom, and
//! control flow is structured: `if`, `switch`, `loop`, and blocks with labels, but no free jumps
//! (ARC-11). Every value is one word: a number, or the address of an object.

use asterion_abi::{Kind, NumberType, RuntimeFunction};

/// A local variable of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub u32);

/// A function of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FunctionId(pub u32);

/// An object that is part of the program and never freed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StaticId(pub u32);

/// A value outside of functions, which the program computes once before it starts (PRG-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalId(pub u32);

/// What `Break` and `Continue` refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LabelId(pub u32);

/// A whole program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// All functions. A [`FunctionId`] is a position in this list.
    pub functions: Vec<Function>,
    /// All static objects. A [`StaticId`] is a position in this list.
    pub statics: Vec<Static>,
    /// How many values outside of functions there are.
    pub globals: u32,
    /// The function that computes the values outside of functions.
    pub start: Option<FunctionId>,
    /// `main`, for a program that runs.
    pub main: Option<FunctionId>,
    /// The tests, for a program that is tested.
    pub tests: Vec<Test>,
}

/// A test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    /// The name of its module, as text.
    pub module: StaticId,
    /// Its name, as text.
    pub name: StaticId,
    /// Its code.
    pub function: FunctionId,
}

/// An object that is part of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Static {
    /// Text.
    Text(String),
    /// An object with fields that are known before the program runs.
    Object {
        /// Its kind: fields or a closure.
        kind: Kind,
        /// The position of its variant.
        tag: u16,
        /// Its fields.
        fields: Vec<StaticField>,
    },
}

/// A field of a static object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticField {
    /// A number.
    Number(u64),
    /// Another static object.
    Static(StaticId),
    /// The address of the code of a function.
    Code(FunctionId),
}

/// How a function is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convention {
    /// By compiled code, which can also end it with a tail call. It gives back its value and a stop
    /// signal, which is zero unless the code was stopped (ARC-26).
    Code,
    /// By the runtime library, without parameters. It gives back zero, or a value and a stop signal
    /// (`Unwind`).
    Entry,
}

/// A function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Its name, for people.
    pub name: String,
    /// How it is called.
    pub convention: Convention,
    /// Its parameters. The caller keeps its references to their values: the function borrows them.
    pub parameters: Vec<LocalId>,
    /// All its locals. A [`LocalId`] is a position in this list.
    pub locals: Vec<Local>,
    /// Its code, which ends with `Return` on every path that does not stop the program.
    pub body: Block,
}

/// A local variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    /// Its name, for people.
    pub name: String,
    /// Whether it holds objects.
    pub class: Class,
}

/// Whether a local holds objects, which have reference counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// A number, a `Bool`, a `Char`, or `()`.
    Number,
    /// The address of an object.
    Object,
    /// An object if bit `bit` of the local `types` is set. That local holds a word that says, for
    /// each type parameter of the function, whether its values are objects (TYP-31).
    Unknown {
        /// The local with the bits.
        types: LocalId,
        /// The bit.
        bit: u32,
    },
}

impl Class {
    /// Whether values of the class can be objects.
    #[must_use]
    pub fn is_counted(self) -> bool {
        match self {
            Class::Number => false,
            Class::Object | Class::Unknown { .. } => true,
        }
    }
}

/// Statements that run after each other.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block(pub Vec<Statement>);

/// A step of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// Gives a local its value. Each local gets its value once, except those that `Set` changes.
    Let(LocalId, Value),
    /// Says that a local exists, so that blocks after it can give it its value with `Set`.
    Declare(LocalId),
    /// Gives a local that already exists the value of another, which it takes over.
    Set(LocalId, LocalId),
    /// Gives a value outside of functions its value, which it takes over.
    SetGlobal(GlobalId, LocalId),
    /// Runs one of two blocks. The condition is 0 or 1.
    If {
        /// The condition.
        condition: LocalId,
        /// What runs if it is 1.
        then: Block,
        /// What runs if it is 0.
        otherwise: Block,
    },
    /// Runs the block with the position of the value, or the last block if there is none.
    Switch {
        /// The position.
        value: LocalId,
        /// One block for each position, and the last one for all others.
        cases: Vec<Block>,
    },
    /// Runs a block again and again, until a `Break` leaves it.
    Loop(LabelId, Block),
    /// Runs a block that a `Break` can leave.
    Labeled(LabelId, Block),
    /// Leaves the loop or block with the label.
    Break(LabelId),
    /// Starts the next round of the loop with the label.
    Continue(LabelId),
    /// Ends the function with a value, which it takes over.
    Return(LocalId),
    /// Ends the function by calling another one, with the same arguments as `Value::Call`.
    TailCall(FunctionId, Vec<LocalId>),
    /// Comes right after the `Let` of a call that can be stopped (ARC-26). If the call gave back a
    /// stop signal, the local of the call gets zero, `value` and `signal` get what the call gave
    /// back, and the block runs, which leaves. `value` is the result of the `handle` that `signal`
    /// names, and the block takes it over.
    Stopped {
        /// The value that the call gave back with the signal.
        value: LocalId,
        /// The signal.
        signal: LocalId,
        /// What runs if the call was stopped.
        then: Block,
    },
    /// Ends the function with a stop signal and a value, which it takes over (ARC-26).
    Unwind {
        /// The result of the `handle` that the signal names.
        value: LocalId,
        /// The signal: never zero.
        signal: LocalId,
    },
    /// Changes a field of an object that only this function and its closures reach: a cell that
    /// holds a variable that can change, which they share. It takes over the new value and lets go
    /// of the old one.
    SetField {
        /// The object.
        object: LocalId,
        /// The position of the field.
        field: u32,
        /// The new value.
        value: LocalId,
    },
    /// Stops the program with a message.
    Panic(LocalId),
    /// Adds a reference to the object in a local.
    Dup(LocalId),
    /// Lets go of a reference to the object in a local.
    Drop(LocalId),
}

/// The value that a `Let` gives a local.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// The value of another local. For an object, this is another reference to it.
    Copy(LocalId),
    /// A number, by its bits.
    Number(u64),
    /// The address of a static object.
    Static(StaticId),
    /// A value outside of functions.
    Global(GlobalId),
    /// Calculates with two numbers, and panics if the result does not fit (TYP-43, TYP-44).
    Arithmetic {
        /// What is calculated.
        operator: Operator,
        /// The type of both numbers.
        number: NumberType,
        /// The left number.
        left: LocalId,
        /// The right number.
        right: LocalId,
        /// The place in the code, as text, for the message.
        place: Option<StaticId>,
    },
    /// Changes the sign of a number, and panics if the result does not fit.
    Negate {
        /// The type of the number.
        number: NumberType,
        /// The number.
        operand: LocalId,
        /// The place in the code, as text, for the message.
        place: Option<StaticId>,
    },
    /// Compares two values: 1 if the comparison holds, otherwise 0.
    Compare {
        /// What has to hold.
        operator: Comparison,
        /// How the values are compared.
        compared: Compared,
        /// The left value.
        left: LocalId,
        /// The right value.
        right: LocalId,
    },
    /// 1 for 0, and 0 for 1.
    Not(LocalId),
    /// Converts a number to another type (TYP-46).
    Convert {
        /// The type of the number.
        from: NumberType,
        /// The type to convert it to.
        to: NumberType,
        /// The number.
        operand: LocalId,
    },
    /// Arithmetic on a whole number that goes around at the ends of its type (TYP-43).
    Wrapping {
        /// What is calculated.
        operator: Operator,
        /// The type of both numbers.
        number: NumberType,
        /// The left number.
        left: LocalId,
        /// The right number.
        right: LocalId,
    },
    /// An operation on the bits of a whole number (TYP-48).
    Bits {
        /// What is calculated.
        operator: BitOperator,
        /// The type of both numbers.
        number: NumberType,
        /// The left number.
        left: LocalId,
        /// The right number, which for a shift is how far to shift.
        right: LocalId,
    },
    /// An operation on a floating-point number that machine instructions do (TYP-47).
    Float {
        /// What is calculated.
        operator: FloatOperator,
        /// The type of the number.
        number: NumberType,
        /// The number.
        operand: LocalId,
    },
    /// Calls a function. It gives back a new value.
    Call(FunctionId, Vec<LocalId>),
    /// Calls a closure with arguments. The closure is the first argument of its function.
    CallClosure(LocalId, Vec<LocalId>),
    /// Calls a function of the runtime library.
    Runtime(RuntimeFunction, Vec<LocalId>),
    /// A new object with fields, which it takes over.
    New {
        /// The position of its variant.
        tag: u16,
        /// Its fields.
        fields: Vec<LocalId>,
    },
    /// A new closure: the code of a function, and the values that it captures, which it takes over.
    Closure(FunctionId, Vec<LocalId>),
    /// A new array with these elements, which it takes over.
    Array(Vec<LocalId>),
    /// A field of an object. Field 0 of a closure is the address of its code, and the values that
    /// it captured come after it.
    Field(LocalId, u32),
    /// The position of the variant of an object.
    Tag(LocalId),
    /// The number of elements of an array, or of bytes of text.
    Length(LocalId),
    /// The element of an array at a position, which was checked.
    Element(LocalId, LocalId),
    /// The bits that say which type parameters stand for objects, for a call.
    Types(Vec<TypeBit>),
    /// A word that no other running `handle` has: the address of a place on the stack of the
    /// function. It is the stop signal of a `handle` (ARC-26). The place says whether the value
    /// that a stop with it carries is of the class, so that the runtime library can let go of a
    /// failure of a task that no one catches (EFF-35).
    Token(Class),
}

/// Whether a type parameter of a called function stands for objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeBit {
    /// Its values are numbers.
    Number,
    /// Its values are objects.
    Object,
    /// As bit `bit` of the local `types` says.
    From {
        /// The local with the bits.
        types: LocalId,
        /// The bit.
        bit: u32,
    },
}

/// What is calculated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operator {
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

/// What an operation on bits calculates (TYP-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOperator {
    /// And.
    And,
    /// Or.
    Or,
    /// Exclusive or.
    Xor,
    /// Shift to the left.
    ShiftLeft,
    /// Shift to the right.
    ShiftRight,
}

/// What an operation on a floating-point number calculates with a machine instruction (TYP-47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatOperator {
    /// The square root.
    Sqrt,
    /// The number without its sign.
    Abs,
    /// The largest whole number not above it.
    Floor,
    /// The smallest whole number not below it.
    Ceil,
    /// The number without its fraction.
    Trunc,
    /// Whether it is `NaN`.
    IsNan,
    /// Whether it is finite, which is neither infinite nor `NaN`.
    IsFinite,
}

/// What a comparison asks.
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

/// How two values are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compared {
    /// As numbers of a type.
    Number(NumberType),
    /// As words that are equal or not, for `Bool`, `Char`, and `()`. `Char` is also ordered.
    Word,
    /// As text (TYP-49).
    Text,
}
