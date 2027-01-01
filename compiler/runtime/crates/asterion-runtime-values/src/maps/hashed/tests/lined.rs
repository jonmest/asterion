//! The entries that a map keeps next to each other for the loops through it, and that it forgets with every change.

use std::collections::BTreeMap;

use asterion_abi::{Kind, Order};
use asterion_runtime_objects::{objects, once};

use crate::maps::hashed;
use crate::maps::hashed::nodes::{LINED, NodeKind, PLACES, ROOT, kind};
use crate::maps::hashed::tests::keys::{self, Keys};
use crate::maps::hashed::tests::looks;
use crate::{arrays, text};

const COUNTS: [u64; 8] = [1, 16, 17, 28, 29, 57, 500, 5_000];

fn each_order(test: impl Fn(u64)) {
    let own = [keys::good, keys::none, keys::same, keys::deep, keys::some].map(Keys::with);
    let orders = own.iter().map(|own| own.evidence);
    for order in orders.chain([u64::from(Order::Unsigned.tag())]) {
        test(order);
    }
    for own in own {
        assert_eq!(objects::count(own.evidence), 1);
        objects::release(own.evidence);
    }
}

fn has_lined(map: u64) -> bool {
    once::known(map, LINED).is_some_and(|known| known != once::NOTED)
}

/// Walks until the map keeps its entries, or a small one shows that it needs no array for that.
fn walk_until_kept(map: u64, model: &BTreeMap<u64, u64>) {
    for _ in 0..3 {
        assert_eq!(looks::walked(map), looks::pairs(model));
    }
    assert!(has_lined(map) || kind(objects::field(map, ROOT)) == NodeKind::Small);
}

// [TYP-91]
#[test]
fn a_map_keeps_its_entries_from_the_second_loop_on() {
    each_order(|order| {
        for count in COUNTS {
            let map = looks::numbers(count, order);
            let model: BTreeMap<u64, u64> = looks::walked(map).into_iter().collect();
            assert_eq!(u64::try_from(model.len()), Ok(count));
            assert!(!has_lined(map), "one loop is not worth it");
            assert_eq!(looks::walked(map), looks::pairs(&model));
            let kept = objects::field(map, LINED);
            assert_eq!(looks::walked(map), looks::pairs(&model));
            assert_eq!(objects::field(map, LINED), kept, "it is made once");
            walk_until_kept(map, &model);
            objects::release(map);
        }
    });
}

// [TYP-91]
#[test]
fn every_change_of_a_map_forgets_its_entries() {
    each_order(|order| {
        for count in COUNTS {
            let mut map = looks::numbers(count, order);
            let mut model: BTreeMap<u64, u64> = looks::walked(map).into_iter().collect();
            let key = *model.keys().nth(model.len() / 2).unwrap();
            for step in 0..8_u64 {
                walk_until_kept(map, &model);
                // In half of the rounds, somebody else has the map and sees none of it.
                let before = (step >= 4).then(|| (map, model.clone()));
                if before.is_some() {
                    objects::retain(map);
                }
                let changed = if step % 4 == 3 { 1 << 30 } else { key };
                let place = looks::place_of(map, changed, order, 0);
                if step % 4 == 2 {
                    map = hashed::without_owned(map, place);
                    model.remove(&changed);
                } else {
                    map = hashed::put_owned(map, place, changed, step + 77, order);
                    model.insert(changed, step + 77);
                }
                assert_eq!(objects::field(map, LINED), 0);
                assert_eq!(looks::walked(map), looks::pairs(&model));
                if let Some((before, model)) = before {
                    assert_ne!(before, map);
                    walk_until_kept(before, &model);
                    objects::release(before);
                }
            }
            objects::release(map);
        }
    });
}

/// The entries have no references of their own, so each value is free as soon as the map lets go of it.
// [TYP-91], [ARC-14]
#[test]
fn a_value_that_leaves_the_map_is_in_no_loop_after_it() {
    let order = u64::from(Order::Unsigned.tag());
    for count in COUNTS {
        let keys: Vec<u64> = (0..count).collect();
        let texts: Vec<u64> = keys.iter().map(|key| text::new(&key.to_string())).collect();
        let given = arrays::new(&texts, Kind::Objects);
        let numbers = (0..count).fold(looks::new(), |map, key| {
            hashed::put_owned(map, looks::place_of(map, key, order, 0), key, 0, order)
        });
        let mut map = hashed::revalued(numbers, given, 0b10).value;
        objects::release(numbers);
        objects::release(given);
        for text in &texts {
            objects::release(*text);
        }
        let model: BTreeMap<u64, u64> = keys.iter().copied().zip(texts.iter().copied()).collect();
        walk_until_kept(map, &model);

        let place = looks::place_of(map, 0, order, 0b10);
        let taken = hashed::take(map, place);
        assert_eq!((taken, objects::count(taken)), (texts[0], 1));
        let new = text::new("new");
        map = hashed::put_owned(map, place, 0, new, order);
        objects::release(taken);
        objects::release(new);
        assert_eq!(objects::field(map, LINED), 0);
        assert_eq!(looks::walked(map)[0], (0, new));
        assert_eq!(objects::count(new), 1);
        objects::release(map);
    }
}

// [TYP-91]
#[test]
fn a_loop_that_stops_early_is_not_worth_it() {
    let map = looks::numbers(5_000, u64::from(Order::Unsigned.tag()));
    for _ in 0..4 {
        objects::release(hashed::walk(map).value);
        assert_ne!(objects::field(map, PLACES), 0);
        assert_eq!(objects::field(map, LINED), 0);
    }
    objects::release(map);
}
