//! Maps against `BTreeMap` of Rust, by random changes.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use asterion_abi::Kind;
use asterion_runtime_objects::objects;

use super::find::{Search, value};
use super::next_leaf;
use super::nodes::{self, BRANCH, ENTRIES, KEYS, LEAF, REST, ROOT, WIDTH};
use super::put::{put, put_owned};
use super::remove::{FEW, without, without_owned};
use super::take;
use crate::orders::{Compares, WithOrder};
use crate::{arrays, text, values};

struct Numbers;

impl Compares for Numbers {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        left.cmp(&right)
    }

    fn hash(&mut self, _: u64) -> u64 {
        0
    }
}

struct ByText;

impl Compares for ByText {
    fn order(&mut self, left: u64, right: u64) -> Ordering {
        text::bytes(left).cmp(text::bytes(right))
    }

    fn hash(&mut self, _: u64) -> u64 {
        0
    }
}

fn empty() -> u64 {
    let array = || arrays::new(&[], Kind::Numbers);
    let root = nodes::new(LEAF, array(), array());
    values::fields(0, &[root, 0], 0b01)
}

fn place_of(map: u64, key: u64, order: &mut impl Compares) -> u64 {
    let root = objects::field(map, ROOT);
    Search { root, key }.with(order).value
}

/// The words of the entries, from leaf to leaf, as a loop goes through them.
fn entries(map: u64) -> Vec<(u64, u64)> {
    let mut found = Vec::new();
    let mut place = u64::from(objects::field(map, ENTRIES) != 0);
    while place != 0 {
        let leaf = super::leaf(map, place);
        let (keys, rest) = (objects::field(leaf, KEYS), objects::field(leaf, REST));
        assert_eq!(arrays::length(keys), arrays::length(rest));
        for at in 0..arrays::length(keys) {
            found.push((arrays::element(keys, at), arrays::element(rest, at)));
        }
        objects::release(leaf);
        place = next_leaf(map, place);
    }
    found
}

/// How deep the leaves are. All of them have to be equally deep, and no node too long, or shorter than
/// `fewest`, which is `FEW` if there is a node after it, and otherwise 0.
fn depth(node: u64, fewest: u64) -> u32 {
    let keys = arrays::length(objects::field(node, KEYS));
    assert!(keys <= WIDTH, "a node has {keys} keys");
    assert!(keys >= fewest, "a node has only {keys} keys");
    if values::tag(node) != BRANCH {
        return 0;
    }
    let children = objects::field(node, REST);
    assert!(keys == arrays::length(children) && keys > 0);
    let depths: Vec<u32> = (0..keys)
        .map(|at| {
            let is_followed = at + 1 < keys;
            let fewest = if is_followed { FEW } else { fewest };
            depth(arrays::element(children, at), fewest)
        })
        .collect();
    let first = depths.first().copied().unwrap_or(0);
    assert!(depths.iter().all(|depth| *depth == first));
    first + 1
}

/// What a function makes of a map that it only borrows, whose reference this lets go of.
fn let_go(map: u64, change: impl FnOnce(u64) -> u64) -> u64 {
    let changed = change(map);
    objects::release(map);
    changed
}

/// The next number of a simple generator.
fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    *seed >> 33
}

// [TYP-91]
#[test]
fn random_changes_do_what_they_do_to_a_map_of_rust() {
    let mut seed = 7;
    for (steps, keys) in [(300, 20), (4_000, 500), (30_000, 9_000), (30_000, 200)] {
        let (mut map, mut model) = (empty(), BTreeMap::new());
        // Older maps, which nothing may change.
        let mut kept = Vec::new();
        for step in 0..steps {
            let key = next(&mut seed) % keys;
            let place = place_of(map, key, &mut Numbers);
            assert_eq!(place & 1 == 1, model.contains_key(&key));
            if place & 1 == 1 {
                assert_eq!(value(map, place, 0), model.get(&key).copied().unwrap_or(0));
            }
            // It grows first, then shrinks to nothing.
            let grows = next(&mut seed) % 10 < if step < steps / 2 { 7 } else { 2 };
            map = match (grows, next(&mut seed) % 3) {
                (true, 0) => let_go(map, |map| put(map, place, key, step, 0)),
                (true, _) => put_owned(map, place, key, step, 0),
                (false, 0) => let_go(map, |map| without(map, place)),
                (false, _) => without_owned(map, place),
            };
            if grows {
                model.insert(key, step);
            } else {
                model.remove(&key);
            }
            if next(&mut seed).is_multiple_of(steps / 20) {
                objects::retain(map);
                kept.push((map, model.clone()));
            }
        }
        kept.push((map, model));
        for (map, model) in kept {
            depth(objects::field(map, ROOT), 0);
            let count = u64::try_from(model.len()).unwrap_or(0);
            assert_eq!(objects::field(map, ENTRIES), count);
            assert_eq!(entries(map), model.into_iter().collect::<Vec<_>>());
            objects::release(map);
        }
    }
}

// [TYP-91]
#[test]
fn a_map_of_texts_lets_go_of_all_of_them() {
    let texts: Vec<u64> = (0..2_000).map(|at| text::new(&format!("k{at}"))).collect();
    let mut seed = 3;
    let mut map = empty();
    for _ in 0..20_000 {
        let at = usize::try_from(next(&mut seed)).unwrap_or(0) % texts.len();
        let key = texts.get(at).copied().unwrap_or(0);
        let place = place_of(map, key, &mut ByText);
        map = match next(&mut seed) % 4 {
            0 => let_go(map, |map| put(map, place, key, key, 0b11)),
            1 => put_owned(map, place, key, key, 0b11),
            2 => let_go(map, |map| without(map, place)),
            _ => without_owned(map, place),
        };
    }
    let entries = entries(map);
    assert!(entries.is_sorted_by(|left, right| text::bytes(left.0) < text::bytes(right.0)));
    objects::release(map);
    for text in texts {
        assert_eq!(objects::count(text), 1);
        objects::release(text);
    }
}

// [TYP-91]
#[test]
fn keys_in_their_order_fill_the_leaves() {
    let map = empty();
    for key in 0..10_000 {
        let place = place_of(map, key, &mut Numbers);
        let changed = put_owned(map, place, key, key, 0);
        assert_eq!(changed, map, "it changes in place");
    }
    let mut leaves = 0;
    let mut place = 1;
    while place != 0 {
        leaves += 1;
        place = next_leaf(map, place);
    }
    assert_eq!(leaves, 10_000_u64.div_ceil(WIDTH));
    objects::release(map);
}

// [TYP-91]
#[test]
fn keys_that_come_backwards_after_others_do_not_get_a_leaf_each() {
    let map = empty();
    let after = (0..10_000).rev().map(|at| 2_000 + at);
    for key in (0..WIDTH * WIDTH).chain(after) {
        let place = place_of(map, key, &mut Numbers);
        assert_eq!(put_owned(map, place, key, key, 0), map);
    }
    depth(objects::field(map, ROOT), 0);
    objects::release(map);
}

// [TYP-91]
#[test]
fn a_value_leaves_its_map_only_if_nothing_else_reaches_it() {
    let mut map = empty();
    for key in 0..3_000 {
        let place = place_of(map, key, &mut Numbers);
        let value = text::new(&format!("v{key}"));
        map = put_owned(map, place, key, value, 0b10);
        objects::release(value);
    }
    let place = place_of(map, 1_234, &mut Numbers);
    // The map, and each node and array on the way, has somebody else once.
    let mut way = vec![map, objects::field(map, ROOT)];
    let mut node = objects::field(map, ROOT);
    let mut path = super::place::Place::new(place).path();
    while values::tag(node) == BRANCH {
        let children = objects::field(node, REST);
        let (child, rest) = path.first();
        (node, path) = (arrays::element(children, child), rest);
        way.extend([children, node]);
    }
    way.push(objects::field(node, REST));
    assert!(way.len() > 6, "the tree has three levels");
    for object in way {
        objects::retain(object);
        let taken = take(map, place, 1);
        assert_eq!(objects::count(taken), 2, "the map has it as well");
        assert_eq!(value(map, place, 0), taken);
        objects::release(taken);
        objects::release(object);
    }
    let taken = take(map, place, 1);
    assert_eq!(
        (objects::count(taken), text::bytes(taken)),
        (1, "v1234".as_bytes())
    );
    assert_ne!(value(map, place, 0), taken);
    // It comes back, and leaves again. Then the map goes away without it.
    let map = put_owned(map, place, 1_234, taken, 0b10);
    objects::release(taken);
    let taken = take(map, place, 1);
    objects::release(map);
    assert_eq!(objects::count(taken), 1);
    objects::release(taken);
}

// [TYP-91]
#[test]
fn a_number_stays_where_it_is() {
    let map = put_owned(empty(), 0, 5, 50, 0);
    let place = place_of(map, 5, &mut Numbers);
    assert_eq!((take(map, place, 0), value(map, place, 0)), (50, 50));
    objects::release(map);
}
