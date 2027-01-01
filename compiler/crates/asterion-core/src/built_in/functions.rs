//! The functions that every target has itself.

use crate::built_in::cell::CellOperation;
use crate::built_in::coding::CodingOperation;
use crate::built_in::collections::CollectionOperation;
use crate::built_in::compress::CompressOperation;
use crate::built_in::crypto::CryptoOperation;
use crate::built_in::grpc::GrpcOperation;
use crate::built_in::http::HttpOperation;
use crate::built_in::numbers::{CountOperation, NumberOperation, WholeOperation};
use crate::built_in::operations::{
    AsyncOperation, BitOperation, FloatOperation, RegexOperation, RunOperation, TextOperation,
};
use crate::built_in::sqlite::SqliteOperation;
use crate::built_in::zones::ZoneOperation;
use crate::ty::{Float, Integer, Number};

/// A function that every target has itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuiltIn {
    /// Text as it is written in code: in quotes, and with escapes (TYP-50).
    Quote,
    /// The same for a character, which is in single quotes.
    QuoteCharacter,
    /// Writes a line to the standard error, for `echo` (PRG-77).
    WriteNote,
    /// A value of `Value` of `std/encoding` as text without spaces, written into one buffer (TYP-26).
    JsonText,
    /// A question to the database of time zones.
    Zone(ZoneOperation),
    /// What a test says to its run, and what it asks for.
    Test(TestOperation),
    /// An operation of a cell of `std/core/cell`.
    Cell(CellOperation),
    /// Notes that the program came to the point with this number, an `i64`, in the list of
    /// [`Program::points`](crate::Program) (CMD-03).
    Reached,
    /// Digests, keys, signatures, and hiding bytes.
    Crypto(CryptoOperation),
    /// A function of `std/text/regex` (PRG-51).
    Regex(RegexOperation),
    /// A database of `SQLite` in memory (PRG-70).
    Sqlite(SqliteOperation),
    /// Making bytes smaller and back.
    Compress(CompressOperation),
    /// A call of gRPC that is open.
    Grpc(GrpcOperation),
    /// Hands the parts of an answer of HTTP over.
    Http(HttpOperation),
    /// The Unicode scalar value of a character, as a `u32` (TYP-57).
    CharCode,
    /// The character with a Unicode scalar value, if the number is one (TYP-57).
    CharFromCode,
    /// Whether a character is a letter in Unicode, as a `Bool` (TYP-62).
    CharIsLetter,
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
    /// The text that a range of bytes is in UTF-8, if it is one (TYP-49).
    FromBytesPart,
    /// Searching, splitting, and changing text.
    Text(TextOperation),
    /// Bytes as text and back, and the escapes of formats.
    Coding(CodingOperation),
    /// Whether text consists of an optional `-` and at least one of the digits `0` to `9` (TYP-53).
    IsWholeNumber,
    /// Whether text is a number with an optional `-`, digits, and optionally a `.` with more
    /// digits and an exponent (TYP-53).
    IsDecimalNumber,
    /// A whole number with a point before its last `places` digits (TYP-50).
    WithPoint,
    /// Whether the number in such a text fits a type.
    Fits(Integer),
    /// Reads a number in a text, whose form the code has checked. For a whole number, that it fits
    /// as well; one with a fraction is the nearest of its type, or infinite.
    Read(Number),
    /// Reads the magnitude of a whole number in a base from 2 to 36, or zero if it is no number,
    /// does not fit `u64`, or is zero.
    ParseBase,
    /// Converts a number to another type. If no number of that type is equal, the result is the
    /// nearest one, rounded only once. Not for types that the number may not fit.
    Convert(Number, Number),
    /// Drops the fraction of a number and gives it as another type for whole numbers, which it fits:
    /// the code before has found that out.
    Narrow(Number, Integer),
    /// Arithmetic and powers of a whole number that a target has itself.
    Whole(WholeOperation, Integer),
    /// An operation on the bits of a whole number.
    Bits(BitOperation, Integer),
    /// How many bits of a whole number are of some kind, as a `usize`.
    Count(CountOperation, Integer),
    /// A function of a floating-point number type.
    Float(FloatOperation, Float),
    /// What a function of a trait for numbers does with `Self`, which only a copy of it knows.
    OfNumber(NumberOperation),
    /// How many elements an array has, as a `usize`.
    ArrayLength,
    /// The element of an array at a position. Panics if there is none (EXP-42).
    ArrayElement,
    /// A copy of an array with another element at a position. Panics if there is none. The target
    /// may change the array itself if nobody can tell the difference (EXP-07).
    ArrayWith,
    /// An array with the elements of a list.
    ArrayFromList,
    /// An array with the elements of a list, from its last element to its first.
    ArrayFromListReversed,
    /// The elements of all arrays in an array, one after the other.
    ArrayFlatten,
    /// An array with the elements of one array, and then those of another.
    ArrayConcat,
    /// The same with a range of another array instead of all of it.
    ArrayConcatRange,
    /// Adds an element at the end of an array that only the caller has: one that it made itself
    /// and has not given to anyone. The array itself is changed, and is the result. Only the
    /// standard library uses this, to build an array in a loop.
    ArrayGrow,
    /// An array with the same element in each of a number of places.
    ArrayRepeat,
    /// A copy of an array with an element added at the end (TYP-60).
    ArrayPush,
    /// An array with the same elements in the opposite order (TYP-60).
    ArrayReverse,
    /// The elements of an array from `from` up to, but not including, `to`, where `from` is not
    /// larger than `to` and `to` is not larger than the length (TYP-60).
    ArraySlice,
    /// The first elements of an array, as many as a count says, or all of them if it has fewer
    /// (TYP-60).
    ArrayTake,
    /// A copy of an array ordered by a pure function that gives an `Ordering`. Equal elements
    /// keep their order (TYP-60).
    ArraySortBy,
    /// A change of an array, a map, or a text, or what a map has at a place.
    Collection(CollectionOperation),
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
    /// Like [`Self::ArrayTake`], for `items = items.take(count)`, in the same way as
    /// [`Self::ArrayPushOwned`].
    ArrayTakeOwned,
    /// Like [`Self::ArrayPush`], for an array in a field of a record that is an element of an
    /// array in a variable, as `stack[i] = { ..stack[i], f: stack[i].f.push(item) }`. The first
    /// argument is that outer array, before those of [`Self::ArrayPush`]. If this made the array
    /// for the same outer array, and only the variable can reach the outer array, the array itself
    /// is changed. Otherwise, the result is a copy noted for the outer array. The compiler adds
    /// this, and no library can use it (EXP-07).
    ArrayPushHeld,
    /// Like [`Self::ArrayWith`], in the same way as [`Self::ArrayPushHeld`].
    ArrayWithHeld,
    /// Like [`Self::ArrayConcat`], in the same way as [`Self::ArrayPushHeld`].
    ArrayConcatHeld,
    /// The array itself, which someone else can reach from now on. An array in a record in an
    /// array is no longer changed in place by [`Self::ArrayPushHeld`] and the others like it
    /// (EXP-07).
    ArrayRelease,
    /// Starting and waiting on tasks, time limits, and simulation.
    Async(AsyncOperation),
    /// A function that runs code of the program, which can have effects.
    Run(RunOperation),
}

impl BuiltIn {
    /// The conversions from a type to each other type.
    fn conversions(from: Number) -> impl Iterator<Item = Self> {
        let others = Number::ALL.into_iter().filter(move |to| *to != from);
        others.map(move |to| Self::Convert(from, to))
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

    /// Everything that a whole-number type has of its own.
    fn whole(ty: Integer) -> impl Iterator<Item = Self> {
        let own = WholeOperation::ALL
            .into_iter()
            .map(move |operation| Self::Whole(operation, ty));
        own.chain(Self::bits(ty))
    }

    /// The function with this name in an `extern "intrinsic"` block of the standard library.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let of_types = Integer::ALL.into_iter();
        let of_types = of_types.flat_map(|ty| [Self::Fits(ty), Self::Read(Number::Integer(ty))]);
        let conversions = Number::ALL.into_iter().flat_map(Self::conversions);
        let whole = Integer::ALL.into_iter().flat_map(Self::whole);
        let floats = [Float::F32, Float::F64].into_iter().flat_map(Self::floats);
        let mut all = [
            Self::Quote,
            Self::QuoteCharacter,
            Self::WriteNote,
            Self::JsonText,
            Self::CharCode,
            Self::CharFromCode,
            Self::CharIsLetter,
            Self::ByteLength,
            Self::Chars,
            Self::FromChars,
            Self::Bytes,
            Self::FromBytes,
            Self::FromBytesPart,
            Self::IsWholeNumber,
            Self::IsDecimalNumber,
            Self::WithPoint,
            Self::ParseBase,
            Self::Read(Number::Float(Float::F32)),
            Self::Read(Number::Float(Float::F64)),
            Self::ArrayLength,
            Self::ArrayElement,
            Self::ArrayWith,
            Self::ArrayFromList,
            Self::ArrayFromListReversed,
            Self::ArrayFlatten,
            Self::ArrayConcat,
            Self::ArrayConcatRange,
            Self::ArrayGrow,
            Self::ArrayRepeat,
            Self::ArrayPush,
            Self::ArrayReverse,
            Self::ArraySlice,
            Self::ArrayTake,
            Self::ArraySortBy,
        ]
        .into_iter()
        .chain(ZoneOperation::ALL.into_iter().map(Self::Zone))
        .chain(TestOperation::ALL.into_iter().map(Self::Test))
        .chain(TextOperation::ALL.into_iter().map(Self::Text))
        .chain(CodingOperation::ALL.into_iter().map(Self::Coding))
        .chain(
            CollectionOperation::IN_LIBRARY
                .into_iter()
                .map(Self::Collection),
        )
        .chain(CryptoOperation::ALL.into_iter().map(Self::Crypto))
        .chain(RegexOperation::ALL.into_iter().map(Self::Regex))
        .chain(SqliteOperation::ALL.into_iter().map(Self::Sqlite))
        .chain(CellOperation::ALL.into_iter().map(Self::Cell))
        .chain(CompressOperation::ALL.into_iter().map(Self::Compress))
        .chain(GrpcOperation::ALL.into_iter().map(Self::Grpc))
        .chain(HttpOperation::ALL.into_iter().map(Self::Http))
        .chain(AsyncOperation::ALL.into_iter().map(Self::Async))
        .chain(RunOperation::ALL.into_iter().map(Self::Run))
        .chain(of_types)
        .chain(conversions)
        .chain(whole)
        .chain(floats)
        .chain(NumberOperation::all().map(Self::OfNumber));
        all.find(|function| function.name() == name)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Quote => "quote".to_owned(),
            Self::QuoteCharacter => "quote_character".to_owned(),
            Self::WriteNote => "write_note".to_owned(),
            Self::JsonText => "json_text".to_owned(),
            Self::Zone(operation) => operation.name().to_owned(),
            Self::Test(operation) => operation.name().to_owned(),
            Self::Cell(operation) => operation.name().to_owned(),
            Self::Reached => "reached".to_owned(),
            Self::Crypto(operation) => operation.name().to_owned(),
            Self::Regex(operation) => operation.name().to_owned(),
            Self::Sqlite(operation) => operation.name().to_owned(),
            Self::Compress(operation) => operation.name().to_owned(),
            Self::Grpc(operation) => operation.name().to_owned(),
            Self::Http(operation) => operation.name().to_owned(),
            Self::CharCode => "char_code".to_owned(),
            Self::CharFromCode => "char_from_code".to_owned(),
            Self::CharIsLetter => "char_is_letter".to_owned(),
            Self::ByteLength => "byte_length".to_owned(),
            Self::Chars => "text_chars".to_owned(),
            Self::FromChars => "text_from_chars".to_owned(),
            Self::Bytes => "text_bytes".to_owned(),
            Self::FromBytes => "text_from_bytes".to_owned(),
            Self::FromBytesPart => "text_from_bytes_part".to_owned(),
            Self::Text(operation) => operation.name().to_owned(),
            Self::Coding(operation) => operation.name().to_owned(),
            Self::IsWholeNumber => "is_whole_number".to_owned(),
            Self::IsDecimalNumber => "is_decimal_number".to_owned(),
            Self::WithPoint => "number_with_point".to_owned(),
            Self::ParseBase => "number_parse_base".to_owned(),
            Self::ArrayLength => "array_length".to_owned(),
            Self::ArrayElement => "array_element".to_owned(),
            Self::ArrayWith => "array_with".to_owned(),
            Self::ArrayFromList => "array_from_list".to_owned(),
            Self::ArrayFromListReversed => "array_from_list_reversed".to_owned(),
            Self::ArrayFlatten => "array_flatten".to_owned(),
            Self::ArrayConcat => "array_concat".to_owned(),
            Self::ArrayConcatRange => "array_concat_range".to_owned(),
            Self::ArrayGrow => "array_grow".to_owned(),
            Self::ArrayRepeat => "array_repeat".to_owned(),
            Self::ArrayPush => "array_push".to_owned(),
            Self::ArrayReverse => "array_reverse".to_owned(),
            Self::ArraySlice => "array_slice".to_owned(),
            Self::ArrayTake => "array_take".to_owned(),
            Self::ArraySortBy => "array_sort_by".to_owned(),
            Self::ArrayShare => "array_share".to_owned(),
            Self::ArrayPushOwned => "array_push_owned".to_owned(),
            Self::ArrayWithOwned => "array_with_owned".to_owned(),
            Self::ArrayConcatOwned => "array_concat_owned".to_owned(),
            Self::ArrayTakeOwned => "array_take_owned".to_owned(),
            Self::ArrayPushHeld => "array_push_held".to_owned(),
            Self::ArrayWithHeld => "array_with_held".to_owned(),
            Self::ArrayConcatHeld => "array_concat_held".to_owned(),
            Self::ArrayRelease => "array_release".to_owned(),
            Self::Collection(operation) => operation.name().to_owned(),
            Self::Async(operation) => operation.name().to_owned(),
            Self::Run(operation) => operation.name().to_owned(),
            Self::Fits(ty) => format!("fits_{}", ty.name()),
            Self::Read(ty) => format!("read_{}", ty.name()),
            Self::Convert(from, to) => name_of_two("convert", from, to),
            Self::Narrow(from, to) => name_of_two("narrow", from, Number::Integer(to)),
            Self::Whole(kind, ty) => format!("{}_{}", kind.name(), ty.name()),
            Self::Bits(kind, ty) => format!("{}_{}", kind.name(), ty.name()),
            Self::Count(kind, ty) => format!("{}_{}", kind.name(), ty.name()),
            Self::Float(kind, ty) => format!("{}_{}", kind.name(), ty.name()),
            Self::OfNumber(operation) => operation.name(),
        }
    }

    /// Whether this built-in function uses effects and receives handlers from its caller.
    #[must_use]
    pub fn has_effects(self) -> bool {
        matches!(self, Self::Async(_) | Self::Run(_))
    }
}

/// The name of a function between two types, such as `convert_i32_to_i64`.
fn name_of_two(name: &str, from: Number, to: Number) -> String {
    format!("{name}_{}_to_{}", from.name(), to.name())
}

/// A function that only the code of a test calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestOperation {
    /// The number of `asterion test --seed`, as a `u64` (MOD-25).
    Seed,
    /// Notes what a test does now, for the message if it does not end (MOD-22). An empty text takes the
    /// note away.
    Note,
    /// Adds a line below the result of a test (MOD-22).
    Remark,
}

impl TestOperation {
    /// All of them.
    const ALL: [Self; 3] = [Self::Seed, Self::Note, Self::Remark];

    /// Its name in code.
    fn name(self) -> &'static str {
        match self {
            Self::Seed => "test_seed",
            Self::Note => "test_note",
            Self::Remark => "test_remark",
        }
    }
}
