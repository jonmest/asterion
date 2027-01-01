//! Maps that change against `BTreeMap` of Rust, with good hashes and with ones that somebody made to have a
//! pattern.

use std::collections::BTreeMap;

use asterion_abi::{Kind, Order};
use asterion_runtime_objects::objects;

use crate::maps::hashed;
use crate::maps::hashed::nodes::{ENTRIES, ROOT};
use crate::maps::hashed::tests::keys::{self, Keys};
use crate::maps::hashed::tests::looks;
use crate::{arrays, text};

/// Random changes of maps, of which older ones are kept, some as tasks share them.
fn random_changes(order: u64, kinds: u64, steps: u64, keys: u64) {
    let mut seed = steps + keys;
    let (mut map, mut model) = (looks::new(), BTreeMap::new());
    let mut kept = Vec::new();
    for step in 0..steps {
        let key = looks::next(&mut seed) % keys;
        let place = looks::place_of(map, key, order, kinds);
        assert_eq!(place & 1 == 1, model.contains_key(&key));
        let written = if kinds & 4 == 0 { step } else { 0 };
        if let Some(known) = model.get(&key) {
            assert_eq!(hashed::value(map, place), *known);
        }
        // It grows first, then shrinks to nothing.
        if looks::next(&mut seed) % 10 < if step < steps / 2 { 7 } else { 2 } {
            map = hashed::put_owned(map, place, key, written, order);
            model.insert(key, written);
        } else {
            map = hashed::without_owned(map, place);
            model.remove(&key);
        }
        if looks::next(&mut seed).is_multiple_of(steps / 40) {
            // From now on, the map has the order, and has to let go of it at the right time.
            assert_eq!(looks::in_order(map, kinds), looks::pairs(&model));
        }
        if looks::next(&mut seed).is_multiple_of(steps / 20) {
            objects::retain(map);
            if kept.len() % 3 == 1 {
                objects::share(map);
            }
            kept.push(Kept {
                map,
                model: model.clone(),
            });
        }
    }
    kept.push(Kept { map, model });
    all_right(kept, kinds);
}

/// A map, and what has to be in it.
struct Kept {
    map: u64,
    model: BTreeMap<u64, u64>,
}

/// Checks each of the maps, and lets go of it.
fn all_right(maps: Vec<Kept>, kinds: u64) {
    for Kept { map, model } in maps {
        let count = looks::checked(objects::field(map, ROOT), 0, 0);
        assert_eq!(usize::try_from(count).unwrap(), model.len());
        assert_eq!(objects::field(map, ENTRIES), u64::from(count));
        for _ in 0..2 {
            assert_eq!(looks::in_order(map, kinds), looks::pairs(&model));
        }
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
    for hash in [
        keys::good,
        keys::none,
        keys::same,
        keys::one_way,
        keys::deep,
        keys::some,
    ] {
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
    let mut map = looks::new();
    let mut kept = Vec::new();
    for step in 0..40_000 {
        let at = usize::try_from(looks::next(&mut seed)).unwrap() % texts.len();
        let key = texts[at];
        let place = looks::place_of(map, key, order, 3);
        map = match looks::next(&mut seed) % 4 {
            0 | 1 => hashed::put_owned(map, place, key, key, order),
            2 => hashed::without_owned(map, place),
            _ if place & 1 == 1 => {
                let taken = hashed::take(map, place);
                assert_eq!(taken, key);
                let map = hashed::put_owned(map, place, key, taken, order);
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
    let found = looks::in_order(map, 3);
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
        let mut map = looks::new();
        for key in 0..size {
            let place = looks::place_of(map, key, order, 2);
            map = hashed::put_owned(map, place, key, held, order);
        }
        let all = i64::try_from(size).unwrap() + 1;
        assert_eq!(objects::count(held), all);

        let place = looks::place_of(map, 0, order, 2);
        let taken = hashed::take(map, place);
        assert_eq!((taken, objects::count(held)), (held, all), "it is moved");
        map = hashed::put_owned(map, place, 0, taken, order);
        objects::release(taken);
        assert_eq!(objects::field(map, ENTRIES), size);
        assert_eq!(objects::count(held), all);

        // Somebody else has the map, so nothing is taken out of it.
        objects::retain(map);
        assert_eq!(hashed::take(map, place), held);
        assert_eq!(objects::count(held), all + 1);
        objects::release(held);
        objects::release(map);

        // Nobody fills this one.
        assert_eq!(hashed::take(map, place), held);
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
    let map = hashed::collected(keys, numbers, u64::from(Order::Text.tag()), 1).value;
    assert_eq!(looks::in_order(map, 1), [(one, 2)]);
    for object in [map, keys, numbers] {
        objects::release(object);
    }
    assert_eq!((objects::count(one), objects::count(other)), (1, 1));
}

// [TYP-91]
#[test]
fn a_map_of_all_keys_at_once_is_that_of_one_after_another() {
    let own = [
        keys::good,
        keys::none,
        keys::same,
        keys::one_way,
        keys::deep,
        keys::some,
    ]
    .map(Keys::with);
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
            let given: Vec<u64> = (0..count).map(|_| looks::next(&mut seed) % most).collect();
            let numbers: Vec<u64> = (0..count).collect();
            let keys = arrays::new(&given, Kind::Numbers);
            let rest = arrays::new(&numbers, Kind::Numbers);
            let map = hashed::collected(keys, rest, order, 0).value;
            let model: BTreeMap<u64, u64> = given.into_iter().zip(numbers).collect();
            assert_eq!(
                usize::try_from(looks::checked(objects::field(map, ROOT), 0, 0)).unwrap(),
                model.len()
            );
            assert_eq!(
                looks::in_order(map, 0),
                model.into_iter().collect::<Vec<_>>()
            );

            // Another one with its keys, which goes on as a map of its own.
            let all = hashed::entries(map, 0).value;
            let mut other =
                hashed::like(map, objects::field(all, 0), objects::field(all, 1), 0).value;
            assert_eq!(looks::in_order(other, 0), looks::in_order(map, 0));
            let place = looks::place_of(other, 1 << 40, order, 0);
            other = hashed::put_owned(other, place, 1 << 40, 5, order);
            let place = looks::place_of(other, 1 << 40, order, 0);
            assert_eq!(hashed::value(other, place), 5);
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
fn changing_a_value_of_a_shared_map_leaves_the_old_one() {
    let order = u64::from(Order::Unsigned.tag());
    let kinds = 0b10;
    for count in [1_u64, 20, 500] {
        let old = text::new("old");
        let mut map = looks::new();
        for key in 0..count {
            let place = looks::place_of(map, key, order, kinds);
            map = hashed::put_owned(map, place, key, old, order);
        }
        assert_eq!(objects::count(old), 1 + i64::try_from(count).unwrap_or(0));
        let target = count / 2;
        let place = looks::place_of(map, target, order, kinds);
        let new = text::new("new");
        objects::retain(map);
        let changed = hashed::put_owned(map, place, target, new, order);
        assert_ne!(changed, map);
        let changed_place = looks::place_of(changed, target, order, kinds);
        assert_eq!(hashed::value(changed, changed_place), new);
        assert_eq!(hashed::value(map, place), old);
        assert_eq!(
            looks::walked(map).len(),
            usize::try_from(count).unwrap_or(0)
        );
        objects::release(changed);
        objects::release(map);
        assert_eq!(objects::count(old), 1);
        assert_eq!(objects::count(new), 1);
        objects::release(old);
        objects::release(new);
    }
}

// [TYP-91]
#[test]
fn removing_keys_from_a_shared_map_leaves_the_old_one() {
    let order = u64::from(Order::Unsigned.tag());
    for count in [1_u64, 17, 100, 3_000] {
        let map = looks::numbers(count, order);
        let model: BTreeMap<u64, u64> = looks::walked(map).into_iter().collect();
        objects::retain(map);
        let mut changed = map;
        for key in model.keys().copied() {
            let place = looks::place_of(changed, key, order, 0);
            changed = hashed::without_owned(changed, place);
        }
        assert_eq!(objects::field(changed, ENTRIES), 0);
        assert_eq!(looks::walked(map), looks::pairs(&model));
        objects::release(changed);
        objects::release(map);
    }
}

// [TYP-91]
#[test]
fn a_number_value_changes_in_place_and_in_a_shared_map() {
    let order = u64::from(Order::Unsigned.tag());
    for count in [1_u64, 20, 500] {
        let map = looks::numbers(count, order);
        let target = count / 2;
        let place = looks::place_of(map, target, order, 0);
        let changed = hashed::put_owned(map, place, target, 777, order);
        assert_eq!(changed, map);
        let place = looks::place_of(map, target, order, 0);
        assert_eq!(hashed::value(map, place), 777);

        objects::retain(map);
        let other = hashed::put_owned(map, place, target, 888, order);
        assert_ne!(other, map);
        let other_place = looks::place_of(other, target, order, 0);
        assert_eq!(hashed::value(other, other_place), 888);
        assert_eq!(hashed::value(map, place), 777);
        objects::release(other);
        objects::release(map);
    }
}
