//! Going through maps, and what they keep of the first time.

use std::collections::BTreeMap;
use std::thread;

use asterion_abi::{Kind, Order, Shape};
use asterion_runtime_objects::{objects, once};

use crate::maps::hashed;
use crate::maps::hashed::nodes::PLACES;
use crate::maps::hashed::tests::keys::{self, Keys};
use crate::maps::hashed::tests::looks;
use crate::{arrays, text};

const COUNTS: [u64; 12] = [0, 1, 16, 17, 28, 29, 30, 56, 57, 500, 5_000, 70_000];

// [TYP-91]
#[test]
fn a_map_keeps_the_order_of_its_entries_until_a_key_comes_or_goes() {
    let own = [keys::good, keys::none, keys::same, keys::deep, keys::some].map(Keys::with);
    let orders = own.iter().map(|own| own.evidence);
    for order in orders.chain([u64::from(Order::Unsigned.tag())]) {
        for count in COUNTS {
            changed_and_walked(count, order);
        }
    }
    for own in own {
        assert_eq!(objects::count(own.evidence), 1);
        objects::release(own.evidence);
    }
}

fn changed_and_walked(count: u64, order: u64) {
    let mut map = looks::numbers(count, order);
    let mut model: BTreeMap<u64, u64> = looks::in_order(map, 0).into_iter().collect();
    let kept = objects::field(map, PLACES);
    assert_eq!(looks::walked(map), looks::pairs(&model));
    assert_eq!(objects::field(map, PLACES), kept);
    assert!(count > 16 || kept == 0, "a small map needs none");
    let Some(key) = model.keys().nth(model.len() / 2).copied() else {
        objects::release(map);
        return;
    };

    // Another value for a key changes nothing, also in a copy.
    objects::retain(map);
    let other = hashed::put_owned(map, looks::place_of(map, key, order, 0), key, 3, order);
    assert_ne!(other, map);
    assert_eq!(objects::field(other, PLACES), kept);
    assert_eq!(looks::walked(map), looks::pairs(&model));
    objects::release(map);
    map = hashed::put_owned(other, looks::place_of(other, key, order, 0), key, 4, order);
    assert_eq!((map, objects::field(map, PLACES)), (other, kept));
    model.insert(key, 4);
    assert_eq!(looks::walked(map), looks::pairs(&model));

    map = hashed::without_owned(map, looks::place_of(map, key, order, 0));
    model.remove(&key);
    assert_eq!(objects::field(map, PLACES), 0);
    assert_eq!(looks::walked(map), looks::pairs(&model));
    map = hashed::put_owned(
        map,
        looks::place_of(map, 1 << 30, order, 0),
        1 << 30,
        5,
        order,
    );
    model.insert(1 << 30, 5);
    assert_eq!(objects::field(map, PLACES), 0);
    assert_eq!(looks::walked(map), looks::pairs(&model));
    objects::release(map);
}

// [TYP-91]
#[test]
fn tasks_that_walk_at_the_same_time_get_the_same() {
    for round in 0..60 {
        let map = looks::numbers(3_000 + round, u64::from(Order::Unsigned.tag()));
        if round % 3 == 0 {
            objects::make_static(map);
        } else {
            objects::share(map);
        }
        thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    objects::retain(map);
                    let found = looks::walked(map);
                    assert!(found.is_sorted() && found.len() > 2_999);
                    // One of them writes the entries next to each other, and others are reading them then.
                    let again = [(); 3].map(|()| looks::walked(map));
                    assert!(again.iter().all(|again| *again == found));
                    // It copies what the others may be finding out.
                    let place = looks::place_of(map, 0, 2, 0);
                    let other = hashed::put_owned(map, place, 0, 9, 2);
                    assert_eq!(looks::walked(other)[0], (0, 9));
                    objects::release(other);
                });
            }
        });
        objects::drop_reference(map);
    }
}

// [TYP-91]
#[test]
fn a_map_with_other_values_has_the_same_keys() {
    let own = [keys::good, keys::none, keys::some].map(Keys::with);
    let orders = own.iter().map(|own| own.evidence);
    for order in orders.chain([u64::from(Order::Unsigned.tag())]) {
        for count in COUNTS {
            let map = looks::numbers(count, order);
            let keys: Vec<u64> = looks::in_order(map, 0)
                .into_iter()
                .map(|(key, _)| key)
                .collect();
            let texts: Vec<u64> = keys.iter().map(|key| text::new(&key.to_string())).collect();
            let given = arrays::new(&texts, Kind::Objects);
            let other = hashed::revalued(map, given, 0b10).value;
            let right: Vec<(u64, u64)> = keys.iter().copied().zip(texts.iter().copied()).collect();
            assert_eq!(looks::walked(other), right);
            assert_eq!(objects::field(other, PLACES), objects::field(map, PLACES));
            for (key, text) in right.iter().step_by(97) {
                let found = hashed::value(other, looks::place_of(other, *key, order, 0b10));
                assert_eq!(found, *text);
            }

            // Without values, and with some again.
            let none = hashed::revalued(other, given, 0b100).value;
            assert!(looks::walked(none).iter().all(|(_, value)| *value == 0));
            let again = hashed::revalued(none, given, 0b10).value;
            assert_eq!(looks::walked(again), right);
            for object in [map, other, none, again, given] {
                objects::release(object);
            }
            for text in texts {
                assert_eq!(objects::count(text), 1);
                objects::release(text);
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
            let map = hashed::collected(given, given, u64::from(Order::Text.tag()), 0b11).value;
            let mut right: Vec<&[u8]> = some.iter().map(String::as_bytes).collect();
            right.sort_unstable();
            right.dedup();
            let found = looks::in_order(map, 0b11);
            let found: Vec<&[u8]> = found.iter().map(|(key, _)| text::bytes(*key)).collect();
            assert_eq!(found, right);
            for object in [map, given].into_iter().chain(keys) {
                objects::release(object);
            }
        }
    }
}

// [TYP-91]
#[test]
fn leaves_with_room_for_values_and_without_are_in_one_map() {
    // Generic code does not know that the values of a set are all `Unit`.
    let order = u64::from(Order::Unsigned.tag());
    for first in [5, 12, 18, 40, 300] {
        for [one, other] in [[0, 4], [4, 0]] {
            let keys: Vec<u64> = (0..first).map(|at| at * 7).collect();
            let given = arrays::new(&keys, Kind::Numbers);
            let nothing = arrays::new(&vec![0; keys.len()], Kind::Numbers);
            let mut map = hashed::collected(given, nothing, order, one).value;
            let mut model: BTreeMap<u64, u64> = keys.iter().map(|key| (*key, 0)).collect();
            for key in 0..200 {
                map =
                    hashed::put_owned(map, looks::place_of(map, key, order, other), key, 0, order);
                model.insert(key, 0);
                assert_eq!(looks::walked(map), looks::pairs(&model));
            }
            for key in (0..200).step_by(2) {
                map = hashed::without_owned(map, looks::place_of(map, key, order, one));
                model.remove(&key);
                assert_eq!(looks::walked(map), looks::pairs(&model));
            }
            for object in [map, given, nothing] {
                objects::release(object);
            }
        }
    }
}

// [TYP-91]
#[test]
fn an_unsorted_walk_keeps_the_places_unknown_and_finds_every_entry() {
    let own = [keys::good, keys::none, keys::same, keys::deep, keys::some].map(Keys::with);
    let orders = own.iter().map(|own| own.evidence);
    for order in orders.chain([u64::from(Order::Unsigned.tag())]) {
        for count in [0u64, 1, 16, 17, 57, 500] {
            let map = looks::numbers(count, order);
            let both = hashed::unsorted(map, 0);
            assert_eq!(both.status, 0);
            let keys = objects::field(both.value, 0);
            let values = objects::field(both.value, 1);
            let keys: Vec<u64> = (0..arrays::length(keys))
                .filter_map(|at| Some(arrays::element(keys, at)))
                .collect();
            let values: Vec<u64> = (0..arrays::length(values))
                .filter_map(|at| Some(arrays::element(values, at)))
                .collect();
            assert_eq!(keys.len(), values.len());
            let mut found: Vec<(u64, u64)> = keys.into_iter().zip(values).collect();
            found.sort_unstable();
            assert_eq!(objects::field(map, PLACES), 0);
            assert_eq!(objects::field(map, hashed::nodes::LINED), 0);
            assert_eq!(found, looks::in_order(map, 0));
            objects::release(both.value);
            objects::release(map);
        }
    }
    for own in own {
        assert_eq!(objects::count(own.evidence), 1);
        objects::release(own.evidence);
    }
}

// [TYP-91]
#[test]
fn an_unsorted_walk_of_a_set_has_no_values_array() {
    let order = u64::from(Order::Unsigned.tag());
    for count in [0u64, 1, 16, 17, 57, 500] {
        let keys: Vec<u64> = (0..count).collect();
        let given = arrays::new(&keys, Kind::Numbers);
        let nothing = arrays::new(&[], Kind::Numbers);
        let map = hashed::collected(given, nothing, order, 4).value;
        let both = hashed::unsorted(map, 4);
        assert_eq!(both.status, 0);
        let keys_array = objects::field(both.value, 0);
        let values_array = objects::field(both.value, 1);
        assert_eq!(arrays::length(keys_array), count);
        assert_eq!(arrays::length(values_array), 0);
        let mut found: Vec<u64> = (0..count)
            .filter_map(|at| Some(arrays::element(keys_array, at)))
            .collect();
        found.sort_unstable();
        assert_eq!(found, keys);
        objects::release(both.value);
        objects::release(map);
        objects::release(given);
        objects::release(nothing);
    }
}

// [TYP-91]
#[test]
fn picked_maps_take_their_values_from_the_array_and_keep_object_counts() {
    let own = [keys::good, keys::none, keys::some].map(Keys::with);
    let orders = own.iter().map(|own| own.evidence);
    for order in orders.chain([u64::from(Order::Unsigned.tag())]) {
        for count in [0u64, 1, 17, 57, 500] {
            let map = looks::numbers(count, order);
            let texts: Vec<u64> = (0..count)
                .map(|at| text::new(&format!("value {at}")))
                .collect();
            let given = arrays::new(&texts, Kind::Objects);
            let picked = hashed::picked(map, given, 0b10);
            let wanted: Vec<(u64, u64)> = looks::in_order(map, 0)
                .into_iter()
                .map(|(key, position)| {
                    let value = usize::try_from(position)
                        .ok()
                        .and_then(|at| texts.get(at))
                        .copied()
                        .unwrap_or(0);
                    (key, value)
                })
                .collect();
            assert_eq!(looks::in_order(picked, 0b10), wanted);
            for text in &texts {
                assert_eq!(objects::count(*text), 3);
            }
            objects::release(picked);
            objects::release(map);
            objects::release(given);
            for text in texts {
                assert_eq!(objects::count(text), 1);
                objects::release(text);
            }
        }
    }
    for own in own {
        assert_eq!(objects::count(own.evidence), 1);
        objects::release(own.evidence);
    }
}

/// An object with one field that holds nothing yet.
fn waiting() -> u64 {
    let object = objects::allocate(asterion_abi::allocation_bytes(1));
    let shape = Shape {
        kind: Kind::Fields,
        tag: 0,
        fields: 1,
    };
    objects::write_header(object, shape, 0);
    objects::set_field(object, 0, 0);
    object
}

/// Several threads find out something for the object at the same time, and see what is kept.
fn found_out_by_all(object: u64) {
    let find_out = || once::keep(object, 0, objects::new_array(3, Kind::Numbers));
    let all = thread::scope(|scope| {
        let tasks = [0; 4].map(|_| scope.spawn(find_out));
        tasks.map(|task| task.join().unwrap())
    });
    assert!(all.iter().all(|one| Some(*one) == once::known(object, 0)));
}

// [TYP-91]
#[test]
fn threads_that_keep_something_at_the_same_time_all_get_the_first() {
    for _ in 0..200 {
        let object = waiting();
        assert_eq!(once::known(object, 0), None);
        objects::share(object);
        found_out_by_all(object);
        objects::drop_reference(object);

        let object = waiting();
        objects::make_static(object);
        found_out_by_all(object);
    }
    let object = waiting();
    let made = objects::new_array(3, Kind::Numbers);
    assert_eq!(once::keep(object, 0, made), made);
    assert_eq!(once::known(object, 0), Some(made));
    objects::release(object);
}
