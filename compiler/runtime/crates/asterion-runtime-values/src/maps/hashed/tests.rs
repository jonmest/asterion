//! Maps against `BTreeMap` of Rust, by random changes, with good hashes and with ones that somebody made to
//! have a pattern.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::ptr;

use asterion_abi::{COUNT, FIELDS, Kind, MASK, Order, SHAPE, Shape};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};

use super::branches::Branch;
use super::leaves::{Columns, Leaf};
use super::nodes::{ENTRIES, HASHED, IN_ORDER, NodeKind, ROOT, WAYS, WIDTH, kind};
use super::place::Hash;
use super::{collected, entries, find, like, put_owned, take, value, without_owned};
use crate::maps::{hashes, ordered};
use crate::{arrays, text, values};

const COMPARE: extern "C" fn(u64, u64, u64, u64, u64) -> Pair = compare;

type Hashes = extern "C" fn(u64, u64, u64, u64) -> Pair;

/// A type of a program whose values are numbers, with a hash of its own.
struct Keys {
    evidence: u64,
}

/// `compare` of the type, which gives an `Ordering`.
extern "C" fn compare(_: u64, _: u64, _: u64, left: u64, right: u64) -> Pair {
    let tag = match left.cmp(&right) {
        Ordering::Less => 0,
        Ordering::Equal => 1,
        Ordering::Greater => 2,
    };
    Pair {
        value: values::fields(tag, &[], 0),
        status: 0,
    }
}

fn ended(value: u64) -> Pair {
    Pair { value, status: 0 }
}

extern "C" fn good(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended(hashes::word(key))
}

/// As a type has it whose order is written by hand.
extern "C" fn none(_: u64, _: u64, _: u64, _: u64) -> Pair {
    ended(0)
}

/// All keys in one place.
extern "C" fn same(_: u64, _: u64, _: u64, _: u64) -> Pair {
    ended(77)
}

/// All on one way through the branches, with other bytes in the leaves.
extern "C" fn one_way(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended(key << (WAYS * 4) | 5)
}

/// Few places, on ways that part late.
extern "C" fn deep(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended((key % 40) << 18 | 3)
}

/// Every third key has none.
extern "C" fn some(_: u64, _: u64, _: u64, key: u64) -> Pair {
    ended(if key.is_multiple_of(3) {
        0
    } else {
        hashes::word(key)
    })
}

fn closure(code: u64) -> u64 {
    let closure = objects::allocate(32);
    memory::write(closure, COUNT, 1);
    let shape = Shape {
        kind: Kind::Closure,
        tag: Order::Called.tag(),
        fields: 1,
    };
    memory::write(closure, SHAPE, shape.word());
    memory::write(closure, MASK, 0);
    memory::write(closure, FIELDS, code);
    closure
}

/// The address of a function, which is the word at a pointer to it.
fn address(function: *const u64) -> u64 {
    // SAFETY: the caller points to a pointer to a function, which is one word.
    unsafe { function.read() }
}

impl Keys {
    fn with(hash: Hashes) -> Self {
        let compare = closure(address(ptr::from_ref(&COMPARE).cast()));
        let hash = closure(address(ptr::from_ref(&hash).cast()));
        Self {
            evidence: values::fields(0, &[compare, hash], 0b11),
        }
    }
}

/// A new map, which does not know yet how its keys are compared.
fn new() -> u64 {
    let root = Leaf::new(0, Columns::none());
    values::fields(0, &[root.node, 0, 0], 0b001)
}

fn place_of(map: u64, key: u64, order: u64, kinds: u64) -> u64 {
    let found = find(map, key, order, kinds);
    assert_eq!(found.status, 0);
    found.value
}

fn in_order(map: u64, kinds: u64) -> Vec<(u64, u64)> {
    let both = entries(map, kinds);
    assert_eq!(both.status, 0);
    let words = |field| {
        let array = objects::field(both.value, field);
        let positions = 0..arrays::length(array);
        positions
            .map(|at| arrays::element(array, at))
            .collect::<Vec<_>>()
    };
    let (keys, mut rest) = (words(0), words(1));
    rest.resize(keys.len(), 0);
    objects::release(both.value);
    keys.into_iter().zip(rest).collect()
}

/// Checks that each entry is where its hash leads, and how full the nodes are. Gives the number of entries.
fn checked(node: u64, depth: u32, way: u64) -> u32 {
    match kind(node) {
        NodeKind::Both => {
            assert_eq!(depth, 0);
            assert!(ordered::length_of(objects::field(node, IN_ORDER)) > 0);
            let ordered = ordered::entries_of(objects::field(node, IN_ORDER)).len();
            checked(objects::field(node, HASHED), 0, 0) + u32::try_from(ordered).unwrap()
        }
        NodeKind::Branch => {
            assert!(depth < WAYS);
            let branch = Branch { node };
            let parts: Vec<u32> = branch.parts().collect();
            assert_eq!(parts.len(), usize::try_from(branch.count()).unwrap());
            let mut fields: Vec<u32> = parts
                .iter()
                .map(|part| branch.field_of(*part).unwrap())
                .collect();
            fields.sort_unstable();
            assert_eq!(
                fields,
                branch.fields().collect::<Vec<_>>(),
                "each child has one part"
            );
            let below = parts.iter().map(|part| {
                let child = objects::field(node, branch.field_of(*part).unwrap());
                let count = checked(child, depth + 1, way | u64::from(*part) << (depth * 4));
                assert!(count > 0, "a branch keeps no empty leaf");
                count
            });
            below.sum()
        }
        NodeKind::Leaf => {
            let leaf = Leaf::of(node);
            assert!(leaf.count <= leaf.room && leaf.room <= WIDTH);
            for at in 0..leaf.count {
                if let Some(Hash(hash)) = leaf.hash(at) {
                    assert_eq!(hash & ((1 << (depth * 4)) - 1), way);
                    assert_eq!(leaf.byte(at), Hash(hash).byte());
                }
            }
            leaf.count
        }
    }
}

/// The next number of a simple generator.
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    *seed >> 33
}

/// Random changes of maps, of which older ones are kept, some as tasks share them.
fn random_changes(order: u64, kinds: u64, steps: u64, keys: u64) {
    let mut seed = steps + keys;
    let (mut map, mut model) = (new(), BTreeMap::new());
    let mut kept = Vec::new();
    for step in 0..steps {
        let key = next(&mut seed) % keys;
        let place = place_of(map, key, order, kinds);
        assert_eq!(place & 1 == 1, model.contains_key(&key));
        let written = if kinds & 4 == 0 { step } else { 0 };
        if let Some(known) = model.get(&key) {
            assert_eq!(value(map, place), *known);
        }
        // It grows first, then shrinks to nothing.
        if next(&mut seed) % 10 < if step < steps / 2 { 7 } else { 2 } {
            map = put_owned(map, place, key, written, order);
            model.insert(key, written);
        } else {
            map = without_owned(map, place);
            model.remove(&key);
        }
        if next(&mut seed).is_multiple_of(steps / 20) {
            objects::retain(map);
            if kept.len() % 3 == 1 {
                objects::share(map);
            }
            kept.push((map, model.clone()));
        }
    }
    kept.push((map, model));
    for (map, model) in kept {
        let count = checked(objects::field(map, ROOT), 0, 0);
        assert_eq!(usize::try_from(count).unwrap(), model.len());
        assert_eq!(objects::field(map, ENTRIES), u64::from(count));
        assert_eq!(in_order(map, kinds), model.into_iter().collect::<Vec<_>>());
        objects::release(map);
    }
}

const SIZES: [(u64, u64); 5] = [
    (300, 20),
    (4_000, 500),
    (30_000, 9_000),
    (30_000, 200),
    (60_000, 18),
];

// [TYP-91]
#[test]
fn random_changes_do_what_they_do_to_a_map_of_rust() {
    for (steps, keys) in SIZES {
        for kinds in [0, 4] {
            random_changes(u64::from(Order::Unsigned.tag()), kinds, steps, keys);
        }
    }
}

// [TYP-91]
#[test]
fn hashes_with_a_pattern_and_keys_without_one_change_nothing() {
    for hash in [good, none, same, one_way, deep, some] {
        let own = Keys::with(hash);
        for (steps, keys) in SIZES {
            random_changes(own.evidence, 0, steps, keys);
        }
        assert_eq!(
            objects::count(own.evidence).abs(),
            1,
            "each map lets go of the order"
        );
        objects::release(own.evidence);
    }
}

// [TYP-91]
#[test]
fn a_map_of_texts_lets_go_of_all_of_them() {
    let texts: Vec<u64> = (0..2_000).map(|at| text::new(&format!("k{at}"))).collect();
    let order = u64::from(Order::Text.tag());
    let mut seed = 3;
    let mut map = new();
    let mut kept = Vec::new();
    for step in 0..40_000 {
        let at = usize::try_from(next(&mut seed)).unwrap() % texts.len();
        let key = texts[at];
        let place = place_of(map, key, order, 3);
        map = match next(&mut seed) % 4 {
            0 | 1 => put_owned(map, place, key, key, order),
            2 => without_owned(map, place),
            _ if place & 1 == 1 => {
                let taken = take(map, place);
                assert_eq!(taken, key);
                let map = put_owned(map, place, key, taken, order);
                objects::release(taken);
                map
            }
            _ => map,
        };
        if step % 4_000 == 0 {
            objects::retain(map);
            kept.push(map);
        }
    }
    let found = in_order(map, 3);
    assert!(found.is_sorted_by(|left, right| text::bytes(left.0) < text::bytes(right.0)));
    assert_eq!(
        found.len(),
        usize::try_from(objects::field(map, ENTRIES)).unwrap()
    );
    kept.push(map);
    for map in kept {
        objects::release(map);
    }
    for text in texts {
        assert_eq!(objects::count(text), 1);
        objects::release(text);
    }
}

// [TYP-91]
#[test]
fn a_value_that_is_taken_out_leaves_a_hole_that_is_freed_and_filled() {
    let order = u64::from(Order::Unsigned.tag());
    for size in [1, 8, 5_000] {
        let held = text::new("held");
        let mut map = new();
        for key in 0..size {
            let place = place_of(map, key, order, 2);
            map = put_owned(map, place, key, held, order);
        }
        let all = i64::try_from(size).unwrap() + 1;
        assert_eq!(objects::count(held), all);

        let place = place_of(map, 0, order, 2);
        let taken = take(map, place);
        assert_eq!((taken, objects::count(held)), (held, all), "it is moved");
        map = put_owned(map, place, 0, taken, order);
        objects::release(taken);
        assert_eq!(objects::field(map, ENTRIES), size);
        assert_eq!(objects::count(held), all);

        // Somebody else has the map, so nothing is taken out of it.
        objects::retain(map);
        assert_eq!(take(map, place), held);
        assert_eq!(objects::count(held), all + 1);
        objects::release(held);
        objects::release(map);

        // Nobody fills this one.
        assert_eq!(take(map, place), held);
        assert_eq!(objects::count(held), all);
        objects::release(map);
        assert_eq!(
            objects::count(held),
            2,
            "the one that was taken out is still there"
        );
        objects::release(held);
        objects::release(held);
    }
}

// [TYP-91]
#[test]
fn of_equal_keys_the_first_one_and_the_last_value_stay() {
    let (one, other) = (text::new("a"), text::new("a"));
    let keys = arrays::new(&[one, other], Kind::Objects);
    let numbers = arrays::new(&[1, 2], Kind::Numbers);
    let map = collected(keys, numbers, u64::from(Order::Text.tag()), 1).value;
    assert_eq!(in_order(map, 1), [(one, 2)]);
    for object in [map, keys, numbers] {
        objects::release(object);
    }
    assert_eq!((objects::count(one), objects::count(other)), (1, 1));
}

// [TYP-91]
#[test]
fn a_map_of_all_keys_at_once_is_that_of_one_after_another() {
    let own = [good, none, same, one_way, deep, some].map(Keys::with);
    let orders = own.iter().map(|own| own.evidence);
    for order in orders.chain([u64::from(Order::Unsigned.tag())]) {
        for (count, most) in [
            (0, 1),
            (1, 1),
            (16, 99),
            (17, 99),
            (900, 7),
            (5_000, 4_000),
            (40_000, 1 << 30),
        ] {
            let mut seed = count;
            let given: Vec<u64> = (0..count).map(|_| next(&mut seed) % most).collect();
            let numbers: Vec<u64> = (0..count).collect();
            let keys = arrays::new(&given, Kind::Numbers);
            let rest = arrays::new(&numbers, Kind::Numbers);
            let map = collected(keys, rest, order, 0).value;
            let model: BTreeMap<u64, u64> = given.into_iter().zip(numbers).collect();
            assert_eq!(
                usize::try_from(checked(objects::field(map, ROOT), 0, 0)).unwrap(),
                model.len()
            );
            assert_eq!(in_order(map, 0), model.into_iter().collect::<Vec<_>>());

            // Another one with its keys, which goes on as a map of its own.
            let all = entries(map, 0).value;
            let mut other = like(map, objects::field(all, 0), objects::field(all, 1), 0).value;
            assert_eq!(in_order(other, 0), in_order(map, 0));
            let place = place_of(other, 1 << 40, order, 0);
            other = put_owned(other, place, 1 << 40, 5, order);
            let place = place_of(other, 1 << 40, order, 0);
            assert_eq!(value(other, place), 5);
            for object in [all, other, map, keys, rest] {
                objects::release(object);
            }
        }
    }
    for own in own {
        assert_eq!(objects::count(own.evidence), 1);
        objects::release(own.evidence);
    }
}

// [TYP-91]
#[test]
fn texts_that_begin_alike_are_in_order() {
    let zeros = |count: usize| "\0".repeat(count);
    let beginnings = [
        String::new(),
        "user:".into(),
        "a longer one than eight bytes ".into(),
    ];
    for beginning in beginnings {
        let mut texts: Vec<String> = (0..500).map(|at| format!("{beginning}{at}")).collect();
        texts.extend((0..12).map(|count| format!("{beginning}{}", zeros(count))));
        texts.extend(
            ["é", "\u{10ffff}", "12345678", "123456789"].map(|end| format!("{beginning}{end}")),
        );
        for some in [&texts[..], &texts[..1], &texts[500..512], &[]] {
            let keys: Vec<u64> = some.iter().map(|one| text::new(one)).collect();
            let given = arrays::new(&keys, Kind::Objects);
            let map = collected(given, given, u64::from(Order::Text.tag()), 0b11).value;
            let mut right: Vec<&[u8]> = some.iter().map(String::as_bytes).collect();
            right.sort_unstable();
            right.dedup();
            let found = in_order(map, 0b11);
            let found: Vec<&[u8]> = found.iter().map(|(key, _)| text::bytes(*key)).collect();
            assert_eq!(found, right);
            for object in [map, given].into_iter().chain(keys) {
                objects::release(object);
            }
        }
    }
}
