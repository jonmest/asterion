//! Compares what the table of the runtime library says about references with what its functions do (ARC-14, ARC-19).
//!
//! The compiler believes the table: a function that takes an object over although the table says that it borrows it
//! would free the object while the program has it. So each function that needs nothing but texts, arrays, maps, and
//! numbers is called here, and the counts of all of its arguments are compared before and after. What such a function
//! needs is made from the names of its parameters.

use std::collections::BTreeMap;

use asterion_abi::RuntimeFunction as F;
use asterion_abi::{
    First, Kind, LAST_ORDER_TAG, PlaceStep, Returns, Runs, RuntimeFunction, with_runtime_functions,
};
use asterion_runtime_objects::objects;
use asterion_runtime_values::{arrays, text, values};

use crate::contracts::seen::{self, Seen};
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
    (Lent, $call:expr) => {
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
    /// A reference of its own.
    Object,
    /// An object that the first argument keeps.
    Lent,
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
    F::TextJoinSix,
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
    F::TextToPercent,
    F::TextFromPercent,
    F::TextFromPercentExactly,
    F::TextToHtml,
    F::DigitsInBase,
    F::BytesFromBase64,
    F::BytesFromHex,
    F::ArrayWithRoom,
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
    F::MapKey,
    F::MapEntries,
    F::MapUnsorted,
    F::MapRevalued,
    F::MapWalk,
    F::MapWalkOn,
    F::MapCollect,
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
    F::HashText,
];

/// Those that put something else into a cell, which is what cells are for.
const CHANGE_CELLS: &[F] = &[F::CellSwap, F::CellReplace];

/// Those that give an object back without a reference.
const LEND: &[F] = &[F::Handler, F::RowHandlers, F::CalleeHandlers];

fn called() -> Vec<(F, Gives)> {
    let lent = LEND.iter().map(|function| (*function, Gives::Lent));
    let objects = GIVE_OBJECTS
        .iter()
        .map(|function| (*function, Gives::Object));
    let numbers = GIVE_NUMBERS
        .iter()
        .map(|function| (*function, Gives::Number));
    objects.chain(numbers).chain(lent).collect()
}

/// The two trees that a map can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tree {
    /// That of `SortedMap`.
    Ordered,
    /// That of `Map`.
    Hashed,
}

/// The trees with which a function is called. Without a map, it does not matter which.
fn trees_of(function: F) -> &'static [Tree] {
    if matches!(function, F::MapLeaf | F::MapNextLeaf) {
        &[Tree::Ordered]
    } else if matches!(
        function,
        F::MapValue | F::MapHold | F::MapTake | F::MapPutOwned | F::MapWithoutOwned
    ) {
        &[Tree::Ordered, Tree::Hashed]
    } else {
        &[Tree::Hashed]
    }
}

/// How many entries a map gets: more than one leaf has, and more than a loop gets at once.
const ENTRIES: usize = 70;

/// The arguments of a call, and everything in them that is counted.
struct Arguments {
    tree: Tree,
    /// The place of a key in the map, if there is one.
    place: u64,
    words: Vec<u64>,
    /// The arguments that are objects, by their position.
    objects: BTreeMap<usize, u64>,
    /// The texts inside of them.
    parts: Vec<u64>,
}

/// The order of texts, and that keys and values are objects, as the functions of maps get them.
const TEXT: u64 = LAST_ORDER_TAG;
const OBJECTS: u64 = 0b11;

/// A `SortedMap` with these keys, each put in at the front.
fn ordered(keys: u64, values: u64) -> u64 {
    let empty = || arrays::new(&[], Kind::Numbers);
    let leaf = values::fields(0, &[empty(), empty()], 0b11);
    let map = values::fields(0, &[leaf, 0], 0b01);
    (0..ENTRIES).fold(map, |map, at| {
        let at = u64::try_from(at).unwrap_or(0);
        let (key, value) = (arrays::element(keys, at), arrays::element(values, at));
        exports::ast_map_put_owned(map, 0, key, value, OBJECTS)
    })
}

impl Arguments {
    /// A text that something else gets the reference to, and that the test keeps as well.
    fn part(&mut self, content: &str) -> u64 {
        let part = text::new(content);
        objects::retain(part);
        self.parts.push(part);
        part
    }

    /// An array of texts that are all different.
    fn texts(&mut self, count: usize) -> u64 {
        let parts: Vec<u64> = (0..count).map(|at| self.part(&format!("t{at}"))).collect();
        let array = arrays::new(&parts, Kind::Objects);
        // The array has references of its own.
        for part in parts {
            objects::release(part);
        }
        array
    }

    /// A map of texts to texts, and the place of its first key.
    fn map(&mut self) -> u64 {
        let (keys, values) = (self.texts(ENTRIES), self.texts(ENTRIES));
        let map = match self.tree {
            Tree::Ordered => ordered(keys, values),
            Tree::Hashed => exports::ast_map_collect(keys, values, TEXT, OBJECTS).value,
        };
        let first = arrays::element(keys, 0);
        self.place = match self.tree {
            Tree::Ordered => 1,
            Tree::Hashed => exports::ast_map_find(map, first, TEXT, OBJECTS).value,
        };
        assert_eq!(self.place & 1, 1, "the key is there");
        objects::release(keys);
        objects::release(values);
        map
    }

    /// Adds the argument for a parameter with this name. Gives back whether this test knows the name.
    fn add(&mut self, name: &str) -> bool {
        let object = match name {
            "text" => Some(text::new("a b,a\n")),
            "left" | "first" | "second" | "third" | "fourth" | "fifth" | "sixth" | "part"
            | "by" | "separator" | "more" | "other" | "start" | "end" | "marks" | "pattern"
            | "item" | "key" | "signs" => Some(text::new("a")),
            "value" | "before" | "after" | "right" => Some(text::new("b")),
            "array" | "parts" | "others" => Some(self.texts(2)),
            "keys" | "values" => Some(self.texts(ENTRIES)),
            "bytes" | "characters" => Some(arrays::new(&[97, 98], Kind::Numbers)),
            "map" => Some(self.map()),
            // The loop has the map then.
            "walk" => {
                let map = self.map();
                let walk = exports::ast_map_walk(map).value;
                objects::release(map);
                Some(walk)
            }
            "cell" => {
                let part = self.part("in the cell");
                Some(values::fields(0, &[part], 0b1))
            }
            // Under the key that the function gets.
            "handlers" => {
                let handler = self.part("handler");
                Some(values::fields(0, &[text::new("a"), handler], 0b11))
            }
            // A record with an array in its first field.
            "object" => {
                let array = self.texts(2);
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
            "place" => Some(self.place),
            "base" => Some(16),
            "plus" => Some(43),
            "number" | "objects" | "to" | "count" | "most" => Some(1),
            "position" | "from" | "at" => Some(0),
            "order" => Some(TEXT),
            "kinds" => Some(OBJECTS),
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
    /// Not to it, but to everything inside of it: the nodes of a map and their arrays, or the array in a record.
    Inside,
}

/// The arguments of a function with this tree.
fn arguments_of(entry: &Entry, tree: Tree) -> Arguments {
    let function = entry.function;
    let mut arguments = Arguments {
        tree,
        place: 0,
        words: Vec::new(),
        objects: BTreeMap::new(),
        parts: Vec::new(),
    };
    for name in entry.parameters {
        assert!(
            arguments.add(name),
            "{function:?} has a parameter `{name}`, of which this test knows nothing"
        );
    }
    if function == F::MapPutOwned && tree == Tree::Hashed {
        // The place says what is an object, and the last argument is the order of the keys.
        arguments.words.pop();
        arguments.words.push(TEXT);
    }
    arguments
}

fn counts(objects: &[u64]) -> Vec<i64> {
    objects.iter().map(|one| objects::count(*one)).collect()
}

/// How many references an argument has before a call and after it. The test keeps one of its own, if there are others.
fn references(function: F, position: usize, others: Others) -> (i64, i64) {
    let is_first = position == 0;
    let before = match others {
        Others::None | Others::Inside if is_first => 1,
        Others::None | Others::Inside | Others::Some => 2,
    };
    let taken = i64::from(is_first && function.first() == First::Taken);
    (before, before - taken)
}

/// Everything that others have while a function is called, with a reference to each thing. The texts that the test
/// keeps never change.
fn seen_by_others(entry: &Entry, arguments: &Arguments, others: Others) -> Vec<Seen> {
    let mut seen = Vec::new();
    for (position, object) in &arguments.objects {
        let name = entry.parameters.get(*position).copied().unwrap_or_default();
        let is_cell = CHANGE_CELLS.contains(&entry.function) && *position == 0;
        if references(entry.function, *position, others).0 == 2 && !is_cell {
            objects::retain(*object);
            seen.push(Seen::of(*object, name, arguments.tree));
        } else if others == Others::Inside {
            for inside in seen::all_inside(*object) {
                objects::retain(inside);
                seen.push(Seen::of(inside, "", arguments.tree));
            }
        }
    }
    seen
}

/// Calls a function, and compares the counts of everything that it got, and what others see of it.
fn compare(entry: &Entry, gives: Gives, tree: Tree, others: Others) {
    let function = entry.function;
    let arguments = arguments_of(entry, tree);
    for (position, object) in &arguments.objects {
        if references(function, *position, others).0 == 2 {
            objects::retain(*object);
        }
    }
    let seen = seen_by_others(entry, &arguments, others);
    let parts = counts(&arguments.parts);
    let result = (entry.call)(&arguments.words);
    match gives {
        Gives::Object => objects::release(result),
        Gives::Lent => {
            assert!(arguments.parts.contains(&result), "{function:?}");
            assert_eq!(counts(&arguments.parts), parts, "{function:?}");
        }
        Gives::Number => {}
    }
    if function.first() == First::Borrowed && !CHANGE_CELLS.contains(&function) {
        // Everything in the first argument is still there.
        assert_eq!(counts(&arguments.parts), parts, "{function:?}, {others:?}");
    }
    for one in seen {
        one.assert_same(&format!("{function:?}, {tree:?}, {others:?}"));
        one.release();
    }
    for (position, object) in &arguments.objects {
        let (_, left) = references(function, *position, others);
        // What has none left is gone with the result, so nobody may look at it.
        if left > 0 {
            let said = format!("{function:?}, argument {position}, {others:?}");
            assert_eq!(objects::count(*object), left, "{said}");
        }
        for _ in 0..left {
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
        for tree in trees_of(*function) {
            compare(entry, *gives, *tree, Others::Some);
            compare(entry, *gives, *tree, Others::None);
            compare(entry, *gives, *tree, Others::Inside);
        }
    }
    // Each function that takes something over is among them, but for those that only the way of a stop needs.
    let mut others = all.iter().filter(|entry| {
        !called
            .iter()
            .any(|(function, _)| *function == entry.function)
    });
    // So is each that lends something.
    assert!(others.all(|entry| {
        entry.function.first() != First::Taken && entry.function.returns() != Returns::Lent
    }));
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
