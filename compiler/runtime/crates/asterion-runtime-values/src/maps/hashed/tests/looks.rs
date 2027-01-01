//! What the tests ask of a map.

use std::collections::BTreeMap;

use asterion_abi::{WALK_COUNT, WALK_LEFT};
use asterion_runtime_objects::{memory, objects};

use crate::arrays;
use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{Columns, Leaf};
use crate::maps::hashed::nodes::{self, HASHED, IN_ORDER, NodeKind, WAYS, WIDTH};
use crate::maps::hashed::place::Hash;
use crate::maps::{hashed, ordered};

/// A new map, which does not know yet how its keys are compared.
pub(super) fn new() -> u64 {
    nodes::new_map(Leaf::new(0, Columns::none()).node, 0, 0)
}

pub(super) fn place_of(map: u64, key: u64, order: u64, kinds: u64) -> u64 {
    let found = hashed::find(map, key, order, kinds);
    assert_eq!(found.status, 0);
    found.value
}

pub(super) fn in_order(map: u64, kinds: u64) -> Vec<(u64, u64)> {
    let both = hashed::entries(map, kinds);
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

/// The keys and values that a loop gets.
pub(super) fn walked(map: u64) -> Vec<(u64, u64)> {
    let started = hashed::walk(map);
    assert_eq!(started.status, 0);
    let (mut walk, mut found) = (started.value, Vec::new());
    loop {
        // Compiled code reads them from the address that the object says.
        let count = usize::try_from(objects::field(walk, WALK_COUNT)).unwrap();
        let words = memory::words(objects::elements(walk), count * 2);
        found.extend(words.chunks_exact(2).map(|entry| (entry[0], entry[1])));
        if objects::field(walk, WALK_LEFT) == 0 {
            break;
        }
        if found.len() % 3 == 0 {
            // Somebody else goes on from here as well.
            objects::retain(walk);
            let other = hashed::walk_on(walk);
            assert_ne!(other, walk);
            objects::release(other);
        }
        walk = hashed::walk_on(walk);
    }
    objects::release(walk);
    found
}

/// A map of numbers with each key once.
pub(super) fn numbers(count: u64, order: u64) -> u64 {
    (0..count).fold(new(), |map, at| {
        let key = at * 7_919 % 1_000_003;
        hashed::put_owned(map, place_of(map, key, order, 0), key, at, order)
    })
}

/// Checks that each entry is where its hash leads, and how full the nodes are. Gives the number of entries.
pub(super) fn checked(node: u64, depth: u32, way: u64) -> u32 {
    match nodes::kind(node) {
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
        NodeKind::Small => {
            assert_eq!(depth, 0);
            let leaf = Leaf::of(node);
            assert!(0 < leaf.count && leaf.count <= leaf.room && leaf.room <= WIDTH);
            assert!((1..leaf.count).all(|at| leaf.key(at - 1) != leaf.key(at)));
            leaf.count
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
pub(super) fn next(seed: &mut u64) -> u64 {
    *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
    *seed >> 33
}

pub(super) fn pairs(model: &BTreeMap<u64, u64>) -> Vec<(u64, u64)> {
    model.iter().map(|(key, value)| (*key, *value)).collect()
}
