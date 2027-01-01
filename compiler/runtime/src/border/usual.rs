//! What each function gets in its usual case.

use std::array;
use std::ptr;

use asterion_abi::RuntimeFunction as F;
use asterion_abi::{Kind, NumberType, Order, PlaceStep, RuntimeFunction};
use asterion_runtime_objects::{memory, objects, reuse};
use asterion_runtime_values::{arrays, text, values};

use super::steps;
use crate::exports;
use crate::table::TABLE;

/// The order of texts, as the functions of maps get it.
fn text_order() -> u64 {
    u64::from(Order::Text.tag())
}

/// That keys and values are objects, as the functions of maps get them.
const OBJECTS: u64 = 0b11;

/// How many entries a map has: more than one leaf holds.
const ENTRIES: usize = 70;

/// The function with this name.
pub(super) fn function(name: &str) -> Option<RuntimeFunction> {
    RuntimeFunction::ALL
        .iter()
        .copied()
        .find(|one| one.name() == name)
}

/// The instructions of a call in its usual case, or none if nobody counts them. It is the least of some calls, because
/// the first ones find out what later ones know.
pub(super) fn count(function: RuntimeFunction) -> Option<u64> {
    let table = memory::address(ptr::from_ref(&TABLE).cast_mut());
    let place = i32::try_from(function.index() * 8).unwrap();
    let code = memory::read(table, place);
    let counts = (0..5).filter_map(|_| {
        let given = arguments(function)?;
        let words = array::from_fn(|at| given.get(at).copied().unwrap_or(0));
        fill_lists();
        Some(steps::of_call(code, words))
    });
    counts.min()
}

/// Gives the thread free blocks of all small sizes, as one has that ran for a while.
fn fill_lists() {
    for size in 1..=160 {
        let blocks: [u64; 4] = array::from_fn(|_| objects::allocate(size * 16));
        for block in blocks {
            reuse::free(memory::pointer(block));
        }
    }
}

fn numbers(elements: &[u64]) -> u64 {
    arrays::new(elements, Kind::Numbers)
}

/// An array that has room for more.
fn with_room(elements: &[u64]) -> u64 {
    exports::ast_array_push_owned(numbers(elements), 4, 0)
}

fn texts(count: usize) -> u64 {
    let texts: Vec<u64> = (0..count).map(|at| text::new(&format!("t{at}"))).collect();
    arrays::new(&texts, Kind::Objects)
}

/// A record of two numbers.
fn record() -> u64 {
    values::fields(0, &[1, 2], 0)
}

/// A map of texts to texts, one of its keys, and the place where that was found.
struct Found {
    inside: u64,
    key: u64,
    place: u64,
}

impl Found {
    fn new() -> Self {
        let keys = texts(ENTRIES);
        let inside = exports::ast_map_collect(keys, texts(ENTRIES), text_order(), OBJECTS).value;
        let key = arrays::element(keys, 0);
        let place = exports::ast_map_find(inside, key, text_order(), OBJECTS).value;
        Self { inside, key, place }
    }
}

/// A map.
fn map() -> u64 {
    Found::new().inside
}

/// A map, the place of one of its keys, and more.
fn at_place(others: &[u64]) -> Vec<u64> {
    let Found { inside, place, .. } = Found::new();
    [&[inside, place], others].concat()
}

/// An object of handlers with one handler, and its key.
fn handlers() -> Vec<u64> {
    let handlers = values::fields(0, &[text::new("Files"), record()], 0b11);
    vec![handlers, text::new("Files")]
}

/// A cell with a record.
fn cell() -> u64 {
    values::fields(0, &[record()], 0b1)
}

/// An array of three numbers that has room for more.
fn three() -> u64 {
    with_room(&[1, 2])
}

fn line() -> u64 {
    text::new("a line, of text")
}

fn double(numbers: &[f64]) -> Vec<u64> {
    let mut words: Vec<u64> = numbers.iter().map(|number| number.to_bits()).collect();
    words.push(NumberType::F64.code());
    words
}

fn whole(word: u64) -> Vec<u64> {
    vec![word, NumberType::I64.code()]
}

/// A function that is counted.
struct Usual {
    function: RuntimeFunction,
    /// What it gets. Nobody else has any of the objects.
    arguments: fn() -> Vec<u64>,
}

/// The arguments of a function. `None` if nobody counts what it does.
pub(super) fn arguments(function: RuntimeFunction) -> Option<Vec<u64>> {
    let usual = USUAL.iter().find(|usual| usual.function == function)?;
    Some((usual.arguments)())
}

macro_rules! usual {
    ($($($function:ident)|+ => $arguments:expr;)*) => {
        const USUAL: &[Usual] = &[$($(Usual {
            function: F::$function,
            arguments: || $arguments,
        },)+)*];
    };
}

usual! {
    Alloc => vec![40];
    Release | Retain | Share | MakeStatic => vec![record()];
    Drop => {
        let one = record();
        objects::retain(one);
        vec![one]
    };
    RetainShared => {
        let one = record();
        objects::share(one);
        vec![one]
    };
    CellRead => vec![cell()];
    CellSwap => vec![cell(), record()];
    CellReplace => {
        let cell = cell();
        vec![cell, objects::field(cell, 0), record()]
    };
    Handler | RowHandlers | CalleeHandlers => handlers();
    Rested => vec![1, 0];

    ArrayNew => vec![3, 0];
    ArrayWithRoom => vec![3];
    ArrayPushOwned => vec![three(), 7, 0];
    ArrayWithOwned => vec![three(), 1, 7];
    ArrayConcatOwned => vec![three(), numbers(&[5, 6, 7]), 0];
    ArrayInsertOwned => vec![three(), 1, 7, 0];
    ArrayRemoveOwned => vec![three(), 1];
    ArrayTakeOwned => vec![three(), 2, 0];
    ArrayReverse => vec![three()];
    ArraySliceOwned => vec![three(), 1, 3, 0];
    EmptyPlace => {
        let object = values::fields(0, &[three()], 0b1);
        vec![object, PlaceStep::path(&[PlaceStep::Field(0)]).unwrap(), 0]
    };

    MapFind => {
        let Found { inside, key, .. } = Found::new();
        vec![inside, key, text_order(), OBJECTS]
    };
    MapValue | MapTake => at_place(&[1]);
    MapKey | MapWithoutOwned => at_place(&[]);
    MapPutOwned => {
        let Found { inside, key, place } = Found::new();
        vec![inside, place, key, text::new("new"), text_order()]
    };
    MapHold | MapWalk => vec![map()];
    MapWalkOn => vec![exports::ast_map_walk(map()).value];
    MapEntries | MapUnsorted => vec![map(), OBJECTS];
    MapCollect => vec![texts(ENTRIES), texts(ENTRIES), text_order(), OBJECTS];
    HashWord => vec![97];
    HashDouble => vec![1.5_f64.to_bits()];
    HashText => vec![text::new("order_17")];
    HashBoth => vec![1_234_567, 7_654_321];

    FloatSin | FloatCos | FloatTan | FloatExp | FloatLn | FloatLog2 | FloatLog10 => {
        double(&[1.5])
    };
    FloatAsin | FloatAcos | FloatAtan => double(&[0.5]);
    FloatPow | FloatRemainder | FloatAtan2 | FloatHypot => double(&[7.5, 2.0]);
    IntegerText => whole(1234);
    FloatText => double(&[1.5]);
    ReadInteger | Fits => whole(text::new("1234"));
    ParseBase => vec![text::new("1234"), 16];
    ReadFloat => vec![text::new("1.5"), NumberType::F64.code()];
    IsWholeNumber | IsDecimalNumber => vec![text::new("1234")];

    CharText | CharIsLetter | QuoteCharacter => vec![u64::from('a')];
    TextFromChars | TextFromBytes => vec![numbers(&[97, 98])];
    TextPadStart | TextPadEnd => vec![text::new("abc"), 6, u64::from(' ')];
    TextJoin => vec![line(), text::new(" and more")];
    TextJoinThree => vec![line(), text::new(" and "), text::new("more")];
    TextJoinSix => vec![line(), text::new(", "), text::new("more"), text::new(" and "), text::new("again"), text::new(".")];
    // The first time, it gets room for more.
    TextAppendOwned => {
        let grown = exports::ast_text_append_owned(line(), text::new(" and more"));
        vec![grown, text::new("!")]
    };
    TextAppendJsonEscaped => {
        let grown = exports::ast_text_append_json_escaped(line(), text::new("a \"b\""));
        vec![grown, text::new("c")]
    };
    TextAppendI64 => {
        let grown = exports::ast_text_append_i64(line(), 1234);
        vec![grown, 1234]
    };
    TextAppendU64 => {
        let grown = exports::ast_text_append_u64(line(), 1234);
        vec![grown, 1234]
    };
    TextAppendF64 => {
        let bits = 1.5f64.to_bits();
        let grown = exports::ast_text_append_f64(line(), bits);
        vec![grown, bits]
    };
    TextJoinParts => vec![text::new(", "), texts(3)];
    TextRepeat | TextTake | TextSkip => vec![line(), 3];
    TextEqual | TextCompare => vec![text::new("order_17"), text::new("order_18")];
    TextContains | TextEndsWith | TextFind | TextRFind | TextWithoutEnd => {
        vec![line(), text::new("text")]
    };
    TextStartsWith | TextWithoutStart => vec![line(), text::new("a line")];
    TextStandsAt => vec![line(), 2, text::new("line")];
    TextReplace => vec![line(), text::new("line"), text::new("part")];
    TextSplit | TextSplitFirst | TextSplitLast => vec![line(), text::new(", ")];
    TextUnit => vec![line(), 2];
    TextPart => vec![line(), 2, 6];
    TextUntil => vec![line(), 0, text::new(",")];
    TextTrimStart | TextTrimEnd | TextTrim => vec![text::new("  text  ")];
    Quote | TextLines | TextWords | TextJsonEscaped | TextToUpper | TextToLower | TextCharCount
        | TextChars | TextBytes => vec![line()];

    BytesToBase64 => vec![numbers(&[97, 98]), 0];
    BytesFromBase64 => vec![text::new("YWI=")];
    BytesToHex => vec![numbers(&[97, 98])];
    BytesFromHex => vec![text::new("6162")];
    TextToPercent => vec![text::new("a b"), text::new("")];
    TextFromPercent => vec![text::new("a%20b"), u64::from(b'+')];
    TextFromPercentExactly => vec![text::new("a%20b")];
    TextToHtml => vec![line()];
    TextHtmlPlain => vec![line()];
    DigitsInBase => vec![1234, 16];
    DigitsInBaseSigned => vec![1234, 16, 1];
    WithPoint => vec![1234, 2];
}
