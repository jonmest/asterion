//! Compares what the table of the runtime library says about references with what its functions do (ARC-14, ARC-19).
//!
//! The compiler believes the table: a function that takes an object over although the table says that it borrows it
//! would free the object while the program has it. So each function that needs nothing but texts, arrays, maps, and
//! numbers is called here, and the counts of all of its arguments are compared before and after. What such a function
//! needs is made from the names of its parameters.

use std::collections::BTreeMap;

use asterion_abi::RuntimeFunction as F;
use asterion_abi::{
    First, Kind, PlaceStep, Returns, Runs, RuntimeFunction, with_runtime_functions,
};
use asterion_runtime_objects::objects;
use asterion_runtime_values::{arrays, text, values};

use crate::exports;

/// A function of the table.
struct Entry {
    function: RuntimeFunction,
    parameters: &'static [&'static str],
    /// Calls it with these arguments, and gives back its value.
    call: fn(&[u64]) -> u64,
}

macro_rules! value {
    (Nothing, $call:expr) => {{
        $call;
        0
    }};
    (Word, $call:expr) => {
        $call
    };
    (Panic, $call:expr) => {
        $call
    };
    (Pair, $call:expr) => {{
        let pair = $call;
        assert_eq!(pair.status, 0, "it was stopped");
        pair.value
    }};
}

macro_rules! entries {
    ($($(#[$meta:meta])* fn $name:ident($($parameter:ident),*) -> $returns:ident = $variant:ident;)*) => {
        /// All functions of the table.
        fn entries() -> Vec<Entry> {
            vec![$(Entry {
                function: RuntimeFunction::$variant,
                parameters: &[$(stringify!($parameter)),*],
                call: |arguments| {
                    assert_eq!(arguments.len(), RuntimeFunction::$variant.parameters());
                    let [$($parameter),*] = *arguments else {
                        return 0;
                    };
                    value!($returns, exports::$name($($parameter),*))
                },
            },)*]
        }
    };
}

with_runtime_functions!(entries);

/// What a function gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gives {
    Object,
    Number,
}

// The functions that are called here. The others wait, run code of the program, ask the system, or take something that
// only the compiler makes.

/// Those that give back an object.
const GIVE_OBJECTS: &[F] = &[
    F::CellSwap,
    F::CellRead,
    F::TextJoin,
    F::TextAppendOwned,
    F::TextJoinThree,
    F::TextReplace,
    F::Quote,
    F::TextSplit,
    F::TextSplitFirst,
    F::TextSplitLast,
    F::TextLines,
    F::TextWords,
    F::TextTrimStart,
    F::TextTrimEnd,
    F::TextJoinParts,
    F::TextRepeat,
    F::TextPadStart,
    F::TextPadEnd,
    F::TextJsonEscaped,
    F::TextPart,
    F::TextToUpper,
    F::TextToLower,
    F::TextTake,
    F::TextSkip,
    F::TextWithoutStart,
    F::TextWithoutEnd,
    F::TextChars,
    F::TextFromChars,
    F::TextBytes,
    F::TextFromBytes,
    F::ArrayPushOwned,
    F::ArrayConcatOwned,
    F::ArrayWithOwned,
    F::ArrayReverse,
    F::ArraySlice,
    F::ArrayTakeOwned,
    F::ArrayInsertOwned,
    F::ArrayRemoveOwned,
    F::MapValue,
    F::MapHold,
    F::MapTake,
    F::MapPutOwned,
    F::MapWithoutOwned,
    F::MapLeaf,
    F::RegexMatches,
    F::RegexGroupNames,
];

/// Those that give back a number, or nothing.
const GIVE_NUMBERS: &[F] = &[
    F::CellReplace,
    F::TextEqual,
    F::TextCompare,
    F::TextContains,
    F::TextStartsWith,
    F::TextEndsWith,
    F::TextUnit,
    F::TextUntil,
    F::TextStandsAt,
    F::TextCharCount,
    F::IsWholeNumber,
    F::IsDecimalNumber,
    F::MapNextLeaf,
    F::RegexIsMatch,
    F::EmptyPlace,
];

fn called() -> Vec<(F, Gives)> {
    let objects = GIVE_OBJECTS
        .iter()
        .map(|function| (*function, Gives::Object));
    let numbers = GIVE_NUMBERS
        .iter()
        .map(|function| (*function, Gives::Number));
    objects.chain(numbers).collect()
}

/// The arguments of a call, and everything in them that is counted.
#[derive(Default)]
struct Arguments {
    words: Vec<u64>,
    /// The arguments that are objects, by their position.
    objects: BTreeMap<usize, u64>,
    /// The texts inside of them.
    parts: Vec<u64>,
}

impl Arguments {
    /// A text that something else gets the reference to, and that the test keeps as well.
    fn part(&mut self, content: &str) -> u64 {
        let part = text::new(content);
        objects::retain(part);
        self.parts.push(part);
        part
    }

    fn array(&mut self) -> u64 {
        let parts = ["one", "two"].map(|content| self.part(content));
        let array = arrays::new(&parts, Kind::Objects);
        // The array has references of its own.
        for part in parts {
            objects::release(part);
        }
        array
    }

    /// The map of `first` and `second`, made with the function that changes maps.
    fn map(&mut self) -> u64 {
        let leaf = values::fields(
            0,
            &[
                arrays::new(&[], Kind::Numbers),
                arrays::new(&[], Kind::Numbers),
            ],
            0b11,
        );
        let mut map = values::fields(0, &[leaf, 0], 0b01);
        for (position, name) in (0..).zip(["first", "second"]) {
            let (key, value) = (self.part(name), self.part("value"));
            map = exports::ast_map_put_owned(map, position << 1, key, value, 0b11);
            // The map has references of its own.
            objects::release(key);
            objects::release(value);
        }
        map
    }

    /// Adds the argument for a parameter with this name. Gives back whether this test knows the name.
    fn add(&mut self, name: &str) -> bool {
        let object = match name {
            "text" => Some(text::new("a b,a\n")),
            "left" | "first" | "second" | "third" | "part" | "by" | "separator" | "more"
            | "other" | "start" | "end" | "marks" | "pattern" | "item" | "key" => {
                Some(text::new("a"))
            }
            "value" | "before" | "after" | "right" => Some(text::new("b")),
            "array" | "parts" | "others" => Some(self.array()),
            "bytes" | "characters" => Some(arrays::new(&[97, 98], Kind::Numbers)),
            "map" => Some(self.map()),
            "cell" => {
                let part = self.part("in the cell");
                Some(values::fields(0, &[part], 0b1))
            }
            // A record with an array in its first field.
            "object" => {
                let array = self.array();
                Some(values::fields(0, &[array], 0b1))
            }
            _ => None,
        };
        if let Some(object) = object {
            self.objects.insert(self.words.len(), object);
            self.words.push(object);
            return true;
        }
        let number = match name {
            // Of a map, 1 is the place of the first key.
            "objects" | "place" | "to" | "count" | "most" => Some(1),
            "position" | "from" | "at" => Some(0),
            "kinds" => Some(0b11),
            "fill" => Some(97),
            "path" => PlaceStep::path(&[PlaceStep::Field(0)]),
            _ => None,
        };
        self.words.extend(number);
        number.is_some()
    }
}

/// Whether somebody else has a reference to the first argument besides the one of the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Others {
    None,
    Some,
}

/// Calls a function, and compares the counts of everything that it got.
fn compare(entry: &Entry, gives: Gives, others: Others) {
    let function = entry.function;
    let mut arguments = Arguments::default();
    for name in entry.parameters {
        assert!(
            arguments.add(name),
            "{function:?} has a parameter `{name}`, of which this test knows nothing"
        );
    }
    let takes = function.first() == First::Taken;
    let changes = function.first() != First::Borrowed;
    for (position, object) in &arguments.objects {
        let is_only = others == Others::None && changes && *position == 0;
        if !is_only {
            objects::retain(*object);
        }
    }
    let counts = |all: &[u64]| {
        all.iter()
            .map(|one| objects::count(*one))
            .collect::<Vec<_>>()
    };
    let parts = counts(&arguments.parts);
    let result = (entry.call)(&arguments.words);
    if gives == Gives::Object {
        objects::release(result);
    }
    for (position, name) in entry.parameters.iter().enumerate() {
        let Some(object) = arguments.objects.get(&position) else {
            continue;
        };
        let is_taken = takes && position == 0;
        if is_taken && others == Others::None {
            // It is gone with the result.
            continue;
        }
        let is_only = others == Others::None && changes && position == 0;
        let expected = if is_taken || is_only { 1 } else { 2 };
        assert_eq!(
            objects::count(*object),
            expected,
            "{function:?}, `{name}`, {others:?}"
        );
        for _ in 0..expected {
            objects::release(*object);
        }
    }
    // Everything that had these texts is gone, so only the reference of the test is left.
    let left = counts(&arguments.parts);
    assert_eq!(left, vec![1; parts.len()], "{function:?}, {others:?}");
    for part in &arguments.parts {
        objects::release(*part);
    }
}

// [ARC-14], [ARC-19]
#[test]
fn each_function_does_with_its_references_what_the_table_says() {
    let all = entries();
    let called = called();
    for (function, gives) in &called {
        let entry = all.iter().find(|entry| entry.function == *function);
        let entry = entry.unwrap();
        compare(entry, *gives, Others::Some);
        if function.first() != First::Borrowed {
            compare(entry, *gives, Others::None);
        }
    }
    // Each function that takes something over is among them, but for those that only the way of a stop needs.
    let mut others = all.iter().filter(|entry| {
        !called
            .iter()
            .any(|(function, _)| *function == entry.function)
    });
    assert!(others.all(|entry| entry.function.first() != First::Taken));
}

// [ARC-19]
#[test]
fn a_function_that_can_wait_or_be_stopped_may_run_other_code() {
    // Only a function that gives back a pair can wait or run a function of the program and pass its stop on.
    for function in RuntimeFunction::ALL {
        if function.returns() == Returns::Pair {
            assert_eq!(function.runs(), Runs::Program, "{function:?}");
        }
    }
}
