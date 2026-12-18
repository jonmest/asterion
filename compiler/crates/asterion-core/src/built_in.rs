//! Functions that every target has itself.

use crate::ty::{Float, Integer, Number};

/// An arithmetic operation whose result can go around at the ends of its type (TYP-43).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WrappingOperation {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
}

impl WrappingOperation {
    /// All of them.
    const ALL: [Self; 3] = [Self::Add, Self::Subtract, Self::Multiply];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Subtract => "sub",
            Self::Multiply => "mul",
        }
    }
}

/// An operation on the bits of a whole number (TYP-48).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitOperation {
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

impl BitOperation {
    /// All of them.
    const ALL: [Self; 5] = [
        Self::And,
        Self::Or,
        Self::Xor,
        Self::ShiftLeft,
        Self::ShiftRight,
    ];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::And => "bit_and",
            Self::Or => "bit_or",
            Self::Xor => "bit_xor",
            Self::ShiftLeft => "shift_left",
            Self::ShiftRight => "shift_right",
        }
    }
}

/// An operation on floating-point numbers (TYP-47).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatOperation {
    /// The square root.
    Sqrt,
    /// A number raised to a power.
    Pow,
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
    /// The sine of an angle in radians.
    Sin,
    /// The cosine of an angle in radians.
    Cos,
    /// The tangent of an angle in radians.
    Tan,
    /// `e` raised to it.
    Exp,
    /// Its natural logarithm.
    Ln,
}

impl FloatOperation {
    /// All of them.
    const ALL: [Self; 14] = [
        Self::Sqrt,
        Self::Pow,
        Self::Abs,
        Self::Floor,
        Self::Ceil,
        Self::Trunc,
        Self::Round,
        Self::IsNan,
        Self::IsFinite,
        Self::Sin,
        Self::Cos,
        Self::Tan,
        Self::Exp,
        Self::Ln,
    ];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::Sqrt => "sqrt",
            Self::Pow => "pow",
            Self::Abs => "abs",
            Self::Floor => "floor",
            Self::Ceil => "ceil",
            Self::Trunc => "trunc",
            Self::Round => "round",
            Self::IsNan => "is_nan",
            Self::IsFinite => "is_finite",
            Self::Sin => "sin",
            Self::Cos => "cos",
            Self::Tan => "tan",
            Self::Exp => "exp",
            Self::Ln => "ln",
        }
    }
}

/// A function of text (TYP-49). Text is a row of Unicode scalar values, and a part of it is
/// found where the same values follow each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextOperation {
    /// Whether a part appears in the text. An empty part does.
    Contains,
    /// Whether the text begins with a part.
    StartsWith,
    /// Whether the text ends with a part.
    EndsWith,
    /// The pieces between a separator that is not empty, from the left, as an array.
    Split,
    /// An array with the two pieces around the first separator, which is not empty, or with only
    /// the text if it has no separator.
    SplitFirst,
    /// The lines as an array. A line ends with `\n` or `\r\n`, and the last one can end with the
    /// text.
    Lines,
    /// The text without spaces, tabs, `\n`, and `\r` at the start. No other character is removed.
    TrimStart,
    /// The same for the end.
    TrimEnd,
    /// The text with every part that is not empty changed to another text, from the left.
    Replace,
    /// The texts of an array with a separator between them.
    Join,
    /// The text a number of times, which is a `usize`.
    Repeat,
    /// The text with its Unicode scalar values in the opposite order.
    Reverse,
    /// The text in capital letters, by the rules of Unicode that do not depend on a language (TYP-62).
    ToUpper,
    /// The text in small letters, by the rules of Unicode that do not depend on a language (TYP-62).
    ToLower,
    /// How many Unicode scalar values the text has, as a `usize` (TYP-62).
    CharCount,
    /// The first few Unicode scalar values of the text, as text (TYP-62).
    Take,
    /// The text without its first few Unicode scalar values (TYP-62).
    Skip,
    /// The text with a character added at the start until it has a number of characters (TYP-62).
    PadStart,
    /// The same for the end (TYP-62).
    PadEnd,
    /// The text with its first units removed, as many as `start` has, where the text starts with
    /// `start` (TYP-62).
    WithoutStart,
    /// The text with its last units removed, as many as `end` has, where the text ends with `end`
    /// (TYP-62).
    WithoutEnd,
}

impl TextOperation {
    /// All of them.
    const ALL: [Self; 21] = [
        Self::Contains,
        Self::StartsWith,
        Self::EndsWith,
        Self::Split,
        Self::SplitFirst,
        Self::Lines,
        Self::TrimStart,
        Self::TrimEnd,
        Self::Replace,
        Self::Join,
        Self::Repeat,
        Self::Reverse,
        Self::ToUpper,
        Self::ToLower,
        Self::CharCount,
        Self::Take,
        Self::Skip,
        Self::PadStart,
        Self::PadEnd,
        Self::WithoutStart,
        Self::WithoutEnd,
    ];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::Contains => "text_contains",
            Self::StartsWith => "text_starts_with",
            Self::EndsWith => "text_ends_with",
            Self::Split => "text_split",
            Self::SplitFirst => "text_split_first",
            Self::Lines => "text_lines",
            Self::TrimStart => "text_trim_start",
            Self::TrimEnd => "text_trim_end",
            Self::Replace => "text_replace",
            Self::Join => "text_join",
            Self::Repeat => "text_repeat",
            Self::Reverse => "text_reverse",
            Self::ToUpper => "text_to_upper",
            Self::ToLower => "text_to_lower",
            Self::CharCount => "text_char_count",
            Self::Take => "text_take",
            Self::Skip => "text_skip",
            Self::PadStart => "text_pad_start",
            Self::PadEnd => "text_pad_end",
            Self::WithoutStart => "text_without_start",
            Self::WithoutEnd => "text_without_end",
        }
    }
}

/// A runtime function for tasks, scopes, time limits, and simulation (EFF-21, EFF-24, EFF-36,
/// EFF-46).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AsyncOperation {
    /// Runs a body with a new scope and waits for all of its tasks.
    Scope,
    /// Starts a task in a scope and returns its handle.
    Spawn,
    /// Waits for a task and returns its result.
    Wait,
    /// Stops a cancelled task and lets other tasks run.
    Check,
    /// Runs a body with a time limit.
    Timeout,
    /// Runs waiting code to the end with a deterministic clock.
    Simulate,
}

impl AsyncOperation {
    /// All of them.
    const ALL: [Self; 6] = [
        Self::Scope,
        Self::Spawn,
        Self::Wait,
        Self::Check,
        Self::Timeout,
        Self::Simulate,
    ];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::Scope => "async_scope",
            Self::Spawn => "async_spawn",
            Self::Wait => "async_wait",
            Self::Check => "async_check",
            Self::Timeout => "async_timeout",
            Self::Simulate => "async_simulate",
        }
    }
}

/// A function that every target has itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltIn {
    /// Text as it is written in code: in quotes, and with escapes (TYP-50).
    Quote,
    /// The same for a character, which is in single quotes.
    QuoteCharacter,
    /// The Unicode scalar value of a character, as a `u32` (TYP-57).
    CharCode,
    /// The character with a Unicode scalar value, if the number is one (TYP-57).
    CharFromCode,
    /// How many bytes a text needs in UTF-8, as a `usize` (TYP-49).
    ByteLength,
    /// The Unicode scalar values of a text, each as a `Char` (TYP-49).
    Chars,
    /// A text with the given `Char` values (TYP-49).
    FromChars,
    /// The bytes of a text in UTF-8 (TYP-49).
    Bytes,
    /// The text that the bytes are in UTF-8, if they are one (TYP-49).
    FromBytes,
    /// Searching, splitting, and changing text.
    Text(TextOperation),
    /// Whether text consists of an optional `-` and at least one of the digits `0` to `9` (TYP-53).
    IsWholeNumber,
    /// Whether text is a number with an optional `-`, digits, and optionally a `.` with more
    /// digits and an exponent (TYP-53).
    IsDecimalNumber,
    /// The floating-point number that is nearest to the number in such a text.
    ReadFloat(Float),
    /// Whether the number in such a text fits a type.
    Fits(Integer),
    /// The number in such a text, which fits the type.
    Read(Integer),
    /// Converts a number to another type. If no number of that type is equal, the result is the
    /// nearest one, rounded only once. Not for types that the number may not fit.
    Convert(Number, Number),
    /// Drops the fraction of a number and converts it to another type, or gives `None` if it does
    /// not fit.
    TryConvert(Number, Number),
    /// Arithmetic on a whole number that goes around at the ends of its type.
    Wrapping(WrappingOperation, Integer),
    /// An operation on the bits of a whole number.
    Bits(BitOperation, Integer),
    /// A function of a floating-point number type.
    Float(FloatOperation, Float),
    /// How many elements an array has, as a `usize`.
    ArrayLength,
    /// The element of an array at a position. Panics if there is none (EXP-42).
    ArrayElement,
    /// A copy of an array with another element at a position. Panics if there is none. The target
    /// may change the array itself if nobody can tell the difference (EXP-07).
    ArrayWith,
    /// An array with the elements of a list.
    ArrayFromList,
    /// An array with the elements of one array, and then those of another.
    ArrayConcat,
    /// Adds an element at the end of an array that only the caller has: one that it made itself
    /// and has not given to anyone. The array itself is changed, and is the result. Only the
    /// standard library uses this, to build an array in a loop.
    ArrayGrow,
    /// A copy of an array with an element added at the end (TYP-60).
    ArrayPush,
    /// An array with the same elements in the opposite order (TYP-60).
    ArrayReverse,
    /// The elements of an array from `from` up to, but not including, `to`, where `from` is not
    /// larger than `to` and `to` is not larger than the length (TYP-60).
    ArraySlice,
    /// A copy of an array ordered by a pure function that gives an `Ordering`. Equal elements
    /// keep their order (TYP-60).
    ArraySortBy,
    /// The array itself, which someone else can reach from now on. An array that only one
    /// variable could reach before is no longer changed in place (EXP-07).
    ArrayShare,
    /// Like [`Self::ArrayPush`], for `items = items.push(item)`. If only the variable can reach
    /// the array, the array itself is changed. Otherwise, the result is a copy that only the
    /// variable can reach. The compiler adds this, and no library can use it (EXP-07).
    ArrayPushOwned,
    /// Like [`Self::ArrayWith`], for `items[i] = item`, in the same way as [`Self::ArrayPushOwned`].
    ArrayWithOwned,
    /// Like [`Self::ArrayConcat`], for `items = items.concat(others)`, in the same way as
    /// [`Self::ArrayPushOwned`].
    ArrayConcatOwned,
    /// Starting and waiting on tasks, time limits, and simulation.
    Async(AsyncOperation),
}

impl BuiltIn {
    /// The conversions from a type to each other type.
    fn conversions(from: Number) -> impl Iterator<Item = Self> {
        let others = Number::ALL.into_iter().filter(move |to| *to != from);
        others.flat_map(move |to| [Self::Convert(from, to), Self::TryConvert(from, to)])
    }

    /// The wrapping operations for a type.
    fn wrapping(ty: Integer) -> impl Iterator<Item = Self> {
        WrappingOperation::ALL
            .into_iter()
            .map(move |operation| Self::Wrapping(operation, ty))
    }

    /// The bit operations for a type.
    fn bits(ty: Integer) -> impl Iterator<Item = Self> {
        BitOperation::ALL
            .into_iter()
            .map(move |operation| Self::Bits(operation, ty))
    }

    /// The floating-point functions for a type.
    fn floats(ty: Float) -> impl Iterator<Item = Self> {
        FloatOperation::ALL
            .into_iter()
            .map(move |operation| Self::Float(operation, ty))
    }

    /// The function with this name in an `extern "intrinsic"` block of the standard library.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let of_types = Integer::ALL.into_iter();
        let of_types = of_types.flat_map(|ty| [Self::Fits(ty), Self::Read(ty)]);
        let conversions = Number::ALL.into_iter().flat_map(Self::conversions);
        let wrapping = Integer::ALL.into_iter().flat_map(Self::wrapping);
        let bits = Integer::ALL.into_iter().flat_map(Self::bits);
        let floats = [Float::F32, Float::F64].into_iter().flat_map(Self::floats);
        let mut all = [
            Self::Quote,
            Self::QuoteCharacter,
            Self::CharCode,
            Self::CharFromCode,
            Self::ByteLength,
            Self::Chars,
            Self::FromChars,
            Self::Bytes,
            Self::FromBytes,
            Self::IsWholeNumber,
            Self::IsDecimalNumber,
            Self::ReadFloat(Float::F32),
            Self::ReadFloat(Float::F64),
            Self::ArrayLength,
            Self::ArrayElement,
            Self::ArrayWith,
            Self::ArrayFromList,
            Self::ArrayConcat,
            Self::ArrayGrow,
            Self::ArrayPush,
            Self::ArrayReverse,
            Self::ArraySlice,
            Self::ArraySortBy,
        ]
        .into_iter()
        .chain(TextOperation::ALL.into_iter().map(Self::Text))
        .chain(AsyncOperation::ALL.into_iter().map(Self::Async))
        .chain(of_types)
        .chain(conversions)
        .chain(wrapping)
        .chain(bits)
        .chain(floats);
        all.find(|function| function.name() == name)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Quote => "quote".to_owned(),
            Self::QuoteCharacter => "quote_character".to_owned(),
            Self::CharCode => "char_code".to_owned(),
            Self::CharFromCode => "char_from_code".to_owned(),
            Self::ByteLength => "byte_length".to_owned(),
            Self::Chars => "text_chars".to_owned(),
            Self::FromChars => "text_from_chars".to_owned(),
            Self::Bytes => "text_bytes".to_owned(),
            Self::FromBytes => "text_from_bytes".to_owned(),
            Self::Text(operation) => operation.name().to_owned(),
            Self::IsWholeNumber => "is_whole_number".to_owned(),
            Self::IsDecimalNumber => "is_decimal_number".to_owned(),
            Self::ReadFloat(ty) => format!("read_{}", ty.name()),
            Self::ArrayLength => "array_length".to_owned(),
            Self::ArrayElement => "array_element".to_owned(),
            Self::ArrayWith => "array_with".to_owned(),
            Self::ArrayFromList => "array_from_list".to_owned(),
            Self::ArrayConcat => "array_concat".to_owned(),
            Self::ArrayGrow => "array_grow".to_owned(),
            Self::ArrayPush => "array_push".to_owned(),
            Self::ArrayReverse => "array_reverse".to_owned(),
            Self::ArraySlice => "array_slice".to_owned(),
            Self::ArraySortBy => "array_sort_by".to_owned(),
            Self::ArrayShare => "array_share".to_owned(),
            Self::ArrayPushOwned => "array_push_owned".to_owned(),
            Self::ArrayWithOwned => "array_with_owned".to_owned(),
            Self::ArrayConcatOwned => "array_concat_owned".to_owned(),
            Self::Async(operation) => operation.name().to_owned(),
            Self::Fits(ty) => format!("fits_{}", ty.name()),
            Self::Read(ty) => format!("read_{}", ty.name()),
            Self::Convert(from, to) => format!("convert_{}_to_{}", from.name(), to.name()),
            Self::TryConvert(from, to) => {
                format!("try_convert_{}_to_{}", from.name(), to.name())
            }
            Self::Wrapping(operation, ty) => {
                format!("wrapping_{}_{}", operation.name(), ty.name())
            }
            Self::Bits(operation, ty) => format!("{}_{}", operation.name(), ty.name()),
            Self::Float(operation, ty) => format!("{}_{}", operation.name(), ty.name()),
        }
    }

    /// Whether this built-in function uses effects and receives handlers from its caller.
    #[must_use]
    pub fn has_effects(self) -> bool {
        matches!(self, Self::Async(_))
    }
}
