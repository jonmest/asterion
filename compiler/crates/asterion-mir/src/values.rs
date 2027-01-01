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
    /// The zero word where an optional object has no value.
    Absent,
    /// The address of a static object.
    Static(StaticId),
    /// A value outside of functions.
    Global(GlobalId),
    /// Calculates with two numbers, and mostly panics if the result does not fit (TYP-43, TYP-44).
    Arithmetic {
        /// What is calculated.
        operator: Operator,
        /// The type of both numbers.
        number: NumberType,
        /// The left number.
        left: LocalId,
        /// The right number.
        right: LocalId,
        /// What happens if the result does not fit.
        unfit: Unfit,
    },
    /// Changes the sign of a number, and mostly panics if the result does not fit.
    Negate {
        /// The type of the number.
        number: NumberType,
        /// The number.
        operand: LocalId,
        /// What happens if the result does not fit.
        unfit: Unfit,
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
    /// Counts bits of a whole number, in the width of its type (TYP-48).
    Count {
        /// Which bits are counted.
        operator: CountOperator,
        /// The type of the number.
        number: NumberType,
        /// The number.
        operand: LocalId,
    },
    /// Calls a function, which takes over the arguments that it says. It gives back a new value.
    Call(FunctionId, Vec<LocalId>, Taken),
    /// A further word that the call gave back whose first word is in the local: the one at this position of
    /// `Function::further`. It is a new value, as the first one is. It comes right after the call and its `Stopped`,
    /// where nobody has moved the first word yet.
    Further(LocalId, u32),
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
    /// A new array of numbers whose elements are several words each, with the words of all
    /// elements one after the other. It takes over nothing that has a count.
    ArrayWide {
        /// How many words one element takes.
        words: u8,
        /// The words of all elements, in their order.
        elements: Vec<LocalId>,
    },
    /// A field of an object. Field 0 of a closure is the address of its code, and the values that
    /// it captured come after it.
    Field(LocalId, u32),
    /// The position of the variant of an object.
    Tag(LocalId),
    /// The number of elements of an array, or of bytes of text.
    Length(LocalId),
    /// The element of an array at a position, which was checked.
    Element(LocalId, LocalId),
    /// One word of an element that takes several words, at a position that was checked.
    ElementWide {
        /// The array.
        array: LocalId,
        /// The position.
        position: LocalId,
        /// How many words one element takes.
        words: u8,
        /// Which word of the element this is, counted from zero.
        word: u8,
    },
    /// The bits that say which type parameters stand for objects, for a call.
    Types(Vec<TypeBit>),
    /// A word that no other running `handle` has: the address of a place on the stack of the
    /// function. It is the stop signal of a `handle` (ARC-26). The place says whether the value
    /// that a stop with it carries is of the class, so that the runtime library can let go of a
    /// failure of a task that no one catches (EFF-35).
    Token(Class),
}

/// What happens if the result of a calculation does not fit into its type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// A panic, whose message has the place in the code, as text.
    Panics(Option<StaticId>),
    /// The value gives a stop signal and says nothing. The `Stopped` that comes right after it leads to other code that
    /// says what is wrong (decision 0124).
    Stops,
}

/// Whether a type parameter of a called function stands for objects, and what they hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeBit {
    /// Its values are numbers.
    Number,
    /// Its values are objects, and nothing in them is closed when nobody has it any more.
    Object,
    /// Its values are objects, and something in them can be closed as soon as nobody has it any more, such as a file.
    Closing,
    /// Its values are objects or zero: an optional object that is present or absent.
    Nullable,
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

/// Which bits of a whole number are counted (TYP-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountOperator {
    /// Those that are 1.
    Ones,
    /// Those that are 0 before the first 1.
    LeadingZeros,
    /// Those that are 0 after the last 1.
    TrailingZeros,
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
    /// The nearest whole number, with a half going away from zero.
    Round,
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

/// The positions of the parameters whose references a function takes over: the caller gives its own away, and
/// the function lets go of it, or hands it on. All others are borrowed: the caller keeps its reference.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Taken(u64);

impl Taken {
    /// None of them.
    pub const NOTHING: Self = Self(0);

    /// These, and the parameter at `position` as well. One behind the 64th stays borrowed.
    #[must_use]
    pub fn and(self, position: usize) -> Self {
        Self(self.0 | bit(position))
    }

    /// Whether the parameter at `position` is one of them.
    #[must_use]
    pub fn has(self, position: usize) -> bool {
        self.0 & bit(position) != 0
    }

    /// Whether there is none.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

fn bit(position: usize) -> u64 {
    let position = u32::try_from(position).ok();
    position
        .and_then(|position| 1u64.checked_shl(position))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::Taken;

    // [ARC-14]
    #[test]
    fn a_position_that_does_not_fit_stays_borrowed() {
        let taken = Taken::NOTHING.and(0).and(63).and(64);
        assert!(taken.has(0) && taken.has(63));
        assert!(!taken.has(1) && !taken.has(64) && !taken.has(1000));
        assert!(Taken::NOTHING.is_empty() && !taken.is_empty());
    }
}
