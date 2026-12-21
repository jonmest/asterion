//! What a `Let` gives a local, and the operators of its calculations.

use asterion_abi::{NumberType, RuntimeFunction};

use crate::tree::{Class, FunctionId, GlobalId, LocalId, StaticId};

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
    /// Whether an object can be used in place for a new object with this tag and fields: its
    /// reference count is one, its shape is that of the new object, and its mask says the same
    /// fields hold objects. Gives 1 if so, otherwise 0. It only reads the object and its fields.
    Reusable {
        /// The old object.
        object: LocalId,
        /// The position of the variant of the new object.
        tag: u16,
        /// The fields of the new object.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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
