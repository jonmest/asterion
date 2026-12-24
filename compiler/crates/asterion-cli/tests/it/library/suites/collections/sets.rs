//! What is right for scripts on sets: `BTreeSet`.

use std::collections::BTreeSet;
use std::mem;

use super::scripts::{self, Kind, Step};

pub(super) const KIND: Kind = Kind {
    name: "sets",
    most: 40,
    names: &[
        "keep",
        "kept",
        "swap",
        "insert",
        "insert",
        "remove",
        "fill",
        "fill",
        "drain",
        "union",
        "intersection",
        "difference",
        "filter",
        "again",
        "ask",
        "ask",
        "order",
    ],
    arguments: |chance, _| {
        let mut all = scripts::numbers(chance, 80);
        all[1] = ["1", "5", "77"][chance.below(3)].to_owned();
        all
    },
    model,
};

fn model(steps: &[Step]) -> Vec<String> {
    let mut set: BTreeSet<i64> = BTreeSet::new();
    let mut other: BTreeSet<i64> = BTreeSet::new();
    let mut kept: BTreeSet<i64> = BTreeSet::new();
    let mut answers = Vec::new();
    for step in steps {
        let [one, two, three] = [0, 1, 2].map(|at| step.number(at));
        let items = (0..three).map(|at| (one + at * two) % 503);
        let mut answer = None;
        match step.name {
            "keep" => kept.clone_from(&set),
            "kept" => answer = Some(shown(&kept)),
            "swap" => mem::swap(&mut set, &mut other),
            "insert" => {
                set.insert(one);
            }
            "remove" => {
                set.remove(&one);
            }
            "fill" => set.extend(items),
            "drain" => {
                for item in items {
                    set.remove(&item);
                }
            }
            "union" => set.extend(&other),
            "intersection" => set = &set & &other,
            "difference" => set = &set - &other,
            "filter" => set.retain(|item| item % 3 != one % 3),
            "again" => set = set.iter().map(|item| item / 2).collect(),
            "ask" => {
                let ends = (set.first(), set.last(), set.contains(&one), set.is_empty());
                let subsets = (set.is_subset(&other), other.is_subset(&set));
                let all = (ends, subsets.0, subsets.1, set.is_disjoint(&other));
                answer = Some(format!("{all:?}"));
            }
            "order" => answer = Some(format!("{:?}", (set == other, set.cmp(&other)))),
            name => panic!("there is no step {name}"),
        }
        answers.push(answer.unwrap_or_else(|| shown(&set)));
    }
    answers
}

fn shown(set: &BTreeSet<i64>) -> String {
    format!("{} {:?}", set.len(), set.iter().collect::<Vec<_>>())
}
