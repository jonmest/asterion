//! What is right for scripts on maps: `BTreeMap`.

use std::collections::BTreeMap;
use std::mem;

use crate::library::suites::chance::Chance;

use super::scripts::{self, Kind, Step};

const STEPS: &[&str] = &[
    "keep",
    "kept",
    "kept",
    "swap",
    "clear",
    "insert",
    "insert",
    "insert",
    "remove",
    "remove",
    "insert_with",
    "update",
    "update",
    "fill",
    "fill",
    "fill",
    "drain",
    "drain",
    "merge",
    "merge_with",
    "filter",
    "map_values",
    "again",
    "get",
    "get",
    "ends",
    "lists",
    "order",
];

pub(super) const NUMBERS: Kind = Kind {
    name: "maps of numbers",
    most: 40,
    names: STEPS,
    arguments,
    model: |steps| model(steps, |number| number, |key| *key),
};

pub(super) const TEXTS: Kind = Kind {
    name: "maps of texts",
    most: 40,
    names: STEPS,
    arguments,
    model: |steps| {
        let mark = |key: &String| key.rsplit('é').next().unwrap().parse().unwrap();
        model(steps, |number| format!("{}é{number}", number % 7), mark)
    },
};

/// `fill` and `drain` go through many keys, some of them in order and some not.
fn arguments(chance: &mut Chance, name: &str) -> Vec<String> {
    if name != "fill" && name != "drain" {
        return scripts::numbers(chance, 200);
    }
    let step = [1, 1, 7, 387, 5002][chance.below(5)];
    let count = [5, 33, 70, 300, 1500][chance.below(5)];
    vec![
        chance.below(5003).to_string(),
        step.to_string(),
        count.to_string(),
    ]
}

fn model<K: Ord + Clone>(
    steps: &[Step],
    key: impl Fn(i64) -> K,
    mark: impl Fn(&K) -> i64,
) -> Vec<String> {
    let mut map: BTreeMap<K, i64> = BTreeMap::new();
    let mut other: BTreeMap<K, i64> = BTreeMap::new();
    let mut kept: BTreeMap<K, i64> = BTreeMap::new();
    let mut answers = Vec::new();
    for step in steps {
        let [one, two, three] = [0, 1, 2].map(|at| step.number(at));
        let mut answer = None;
        match step.name {
            "keep" => kept.clone_from(&map),
            "kept" => answer = Some(shown(&kept, &mark)),
            "swap" => mem::swap(&mut map, &mut other),
            "get" => {
                let found = map.get(&key(one));
                let or = map.get(&key(two)).copied().unwrap_or(-1);
                answer = Some(format!("{:?}", (found, or, map.contains_key(&key(three)))));
            }
            "ends" => {
                let marked = |(key, value): (&K, &i64)| (mark(key), *value);
                let first = map.first_key_value().map(marked);
                let last = map.last_key_value().map(marked);
                answer = Some(format!("{:?}", (map.is_empty(), first, last)));
            }
            "lists" => {
                let sums = (sum(map.keys().map(&mark)), sum(map.values().copied()));
                let any = map.values().any(|value| *value == one);
                answer = Some(format!("{:?}", (map.len(), sums.0, sums.1, any)));
            }
            "order" => {
                let order = map.keys().cmp(other.keys());
                answer = Some(format!("{:?}", (map == other, order)));
            }
            _ => change(step, &mut map, &other, &key),
        }
        answers.push(answer.unwrap_or_else(|| shown(&map, &mark)));
    }
    answers
}

/// Carries out a step that changes the map.
fn change<K: Ord + Clone>(
    step: &Step,
    map: &mut BTreeMap<K, i64>,
    other: &BTreeMap<K, i64>,
    key: impl Fn(i64) -> K,
) {
    let [one, two, three] = [0, 1, 2].map(|at| step.number(at));
    let keys = (0..three).map(|at| (key((one + at * two) % 5003), at));
    match step.name {
        "clear" => map.clear(),
        "insert" => {
            map.insert(key(one), two);
        }
        "remove" => {
            map.remove(&key(one));
        }
        "insert_with" => put(map, key(one), two, 3),
        "update" => {
            let old = map.get(&key(one)).copied().unwrap_or(two);
            map.insert(key(one), (old * 5 + 1) % 1009);
        }
        "fill" => map.extend(keys),
        "drain" => {
            for (key, _) in keys {
                map.remove(&key);
            }
        }
        // `again` makes the map from its own pairs and those of the other one, which win.
        "merge" | "again" => map.extend(other.clone()),
        "merge_with" => {
            for (key, value) in other.clone() {
                put(map, key, value, 7);
            }
        }
        "filter" => map.retain(|_, value| *value % 3 != one % 3),
        "map_values" => {
            for value in map.values_mut() {
                *value = (*value + one) % 1009;
            }
        }
        name => panic!("there is no step {name}"),
    }
}

/// Puts a value in, or combines it with the one that is there.
fn put<K: Ord>(map: &mut BTreeMap<K, i64>, key: K, value: i64, times: i64) {
    let entry = map.entry(key);
    entry
        .and_modify(|old| *old = (*old * times + value) % 1009)
        .or_insert(value);
}

fn shown<K>(map: &BTreeMap<K, i64>, mark: impl Fn(&K) -> i64) -> String {
    let all = map.iter().fold(0, |all, (key, value)| {
        (all * 31 + mark(key) * 7 + value) % 1_000_003
    });
    format!("{} {all}", map.len())
}

fn sum(numbers: impl Iterator<Item = i64>) -> i64 {
    numbers.fold(0, |all, number| (all * 31 + number) % 1_000_003)
}
