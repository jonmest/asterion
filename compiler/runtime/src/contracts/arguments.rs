//! The arguments for a call of each function of the runtime library, made from the names of its parameters.

use std::collections::BTreeMap;

use asterion_abi::RuntimeFunction as F;
use asterion_abi::{Kind, ORDER_ITSELF, Order, PlaceStep};
use asterion_runtime_objects::objects;
use asterion_runtime_values::{arrays, text, values};

use crate::exports;

/// How many entries a map gets: more than one leaf has, and more than a loop gets at once.
const ENTRIES: usize = 70;

/// How the arrays that a function gets have their elements (decision 0121).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    /// Each has its own.
    Whole,
    /// Each is a part of another array, which somebody else has.
    Part,
    /// Each is a part of another array, which nobody has any more.
    LonePart,
}

/// The two trees that a map can have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Tree {
    /// That of `SortedMap`.
    Ordered,
    /// That of `Map`.
    Hashed,
}

/// The arguments of a call, and everything in them that is counted.
pub(super) struct Arguments {
    pub(super) tree: Tree,
    form: Form,
    /// The arrays that others have, whose elements the arguments share.
    pub(super) wholes: Vec<u64>,
    /// The place of a key in the map, if there is one.
    place: u64,
    pub(super) words: Vec<u64>,
    /// The arguments that are objects, by their position.
    pub(super) objects: BTreeMap<usize, u64>,
    /// The texts inside of them.
    pub(super) parts: Vec<u64>,
}

/// That keys and values are objects, as the functions of maps get it.
const OBJECTS: u64 = 0b11;

/// The order of texts, as they get it.
fn of_texts() -> u64 {
    u64::from(Order::Text.tag())
}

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
        let array = self.array(&parts, Kind::Objects);
        // The array has references of its own.
        for part in parts {
            objects::release(part);
        }
        array
    }

    /// An array of some elements, of which there are some, in the form that this call is for.
    fn array(&mut self, elements: &[u64], kind: Kind) -> u64 {
        let (last, before) = elements.split_last().unwrap();
        if self.form == Form::Whole {
            return arrays::new(elements, kind);
        }
        let holds = u64::from(kind == Kind::Objects);
        // It grows alone, so it has free room. Then others have it, and the next push takes a place behind it.
        let start = arrays::new(&before[..before.len() - 1], kind);
        let whole = arrays::push_owned(start, before[before.len() - 1], holds);
        objects::retain(whole);
        let array = arrays::push_owned(whole, *last, holds);
        assert_eq!(
            objects::elements(array),
            objects::elements(whole),
            "they share"
        );
        if self.form == Form::Part {
            self.wholes.push(whole);
        } else {
            objects::release(whole);
        }
        array
    }

    /// A map of texts to texts, and the place of its first key.
    fn map(&mut self) -> u64 {
        let (keys, values) = (self.texts(ENTRIES), self.texts(ENTRIES));
        let map = match self.tree {
            Tree::Ordered => ordered(keys, values),
            Tree::Hashed => exports::ast_map_collect(keys, values, of_texts(), OBJECTS).value,
        };
        let first = arrays::element(keys, 0);
        self.place = match self.tree {
            Tree::Ordered => 1,
            Tree::Hashed => exports::ast_map_find(map, first, of_texts(), OBJECTS).value,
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
            | "item" | "key" | "signs" | "list" => Some(text::new("a")),
            "value" | "before" | "after" | "right" => Some(text::new("b")),
            "array" | "parts" | "others" => Some(self.texts(2)),
            "keys" | "values" => Some(self.texts(ENTRIES)),
            "bytes" | "characters" => Some(self.array(&[97, 98], Kind::Numbers)),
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
            "number" | "for_url" | "objects" | "to" | "count" | "most" | "length" | "link" => {
                Some(1)
            }
            "position" | "from" | "at" => Some(0),
            "order" => Some(of_texts()),
            "kinds" => Some(OBJECTS),
            "fill" => Some(97),
            "descending" => Some(0),
            "how" => Some(ORDER_ITSELF << 16),
            "path" => PlaceStep::path(&[PlaceStep::Field(0)]),
            "digits" => Some(1234),
            "places" => Some(2),
            "negative" => Some(1),
            _ => None,
        };
        self.words.extend(number);
        number.is_some()
    }
}

/// The arguments of a function with these parameters.
pub(super) fn arguments_of(function: F, parameters: &[&str], tree: Tree, form: Form) -> Arguments {
    let mut arguments = Arguments {
        tree,
        form,
        wholes: Vec::new(),
        place: 0,
        words: Vec::new(),
        objects: BTreeMap::new(),
        parts: Vec::new(),
    };
    for name in parameters {
        assert!(
            arguments.add(name),
            "{function:?} has a parameter `{name}`, of which this test knows nothing"
        );
    }
    if function == F::MapPutOwned && tree == Tree::Hashed {
        // The place says what is an object, and the last argument is the order of the keys.
        arguments.words.pop();
        arguments.words.push(of_texts());
    }
    arguments
}
