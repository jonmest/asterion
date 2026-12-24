//! What is right for scripts on arrays and queues: `Vec` and `VecDeque`.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::mem;

use super::scripts::{self, Kind, Step};

pub(super) const KIND: Kind = Kind {
    name: "arrays",
    most: 40,
    names: &[
        "keep",
        "kept",
        "swap",
        "push",
        "push",
        "push",
        "grow",
        "grow",
        "set",
        "assign",
        "insert",
        "insert",
        "remove",
        "remove",
        "concat",
        "reverse",
        "take",
        "skip",
        "take_last",
        "skip_last",
        "slice",
        "sort",
        "sort down",
        "sort_by",
        "sort_by down",
        "sort_by text",
        "sort_with",
        "distinct",
        "distinct_by",
        "enqueue",
        "enqueue",
        "dequeue",
        "ends",
        "get",
        "contains",
        "conditions",
        "smallest",
        "sum",
        "map",
        "filter_map",
        "flat_map",
        "partition",
        "while",
        "zip",
        "group_by",
        "count_by",
        "chunks",
        "windows",
        "join",
        "order",
        "repeat",
    ],
    arguments: |chance, _| scripts::numbers(chance, 40),
    model,
};

fn model(steps: &[Step]) -> Vec<String> {
    let mut items: Vec<i64> = Vec::new();
    let mut others: Vec<i64> = Vec::new();
    let mut kept: Vec<i64> = Vec::new();
    let mut queue: VecDeque<i64> = VecDeque::new();
    let mut answers = Vec::new();
    for step in steps {
        let mut answer = None;
        match step.name {
            "keep" => kept.clone_from(&items),
            "kept" => answer = Some(format!("{kept:?}")),
            "swap" => mem::swap(&mut items, &mut others),
            "concat" => items.extend(&others),
            "enqueue" => {
                queue.push_back(step.number(0));
                answer = Some(format!("{} {queue:?}", queue.len()));
            }
            "dequeue" => {
                let first = queue.pop_front().map(|first| format!("{first} "));
                let first = first.unwrap_or_default();
                answer = Some(format!("{first}{} {queue:?}", queue.len()));
            }
            _ if changed(step, &mut items) => {}
            _ => answer = Some(asked(step, &items, &others)),
        }
        answers.push(answer.unwrap_or_else(|| format!("{items:?}")));
    }
    answers
}

/// Carries out a step that changes the array. Says whether it is one.
fn changed(step: &Step, items: &mut Vec<i64>) -> bool {
    let (count, len) = (step.count(0), items.len());
    let two = step.number(1);
    match step.name {
        "push" => items.push(step.number(0)),
        "grow" => items.extend(0..step.number(0)),
        "set" | "assign" => {
            if len > 0 {
                items[count % len] = two;
            }
        }
        "insert" => items.insert(count % (len + 1), two),
        "remove" => {
            if len > 0 {
                items.remove(count % len);
            }
        }
        "reverse" => items.reverse(),
        "take" => items.truncate(count),
        "skip" => drop(items.drain(..count.min(len))),
        "take_last" => drop(items.drain(..len.saturating_sub(count))),
        "skip_last" => items.truncate(len.saturating_sub(count)),
        "slice" => {
            let to = step.count(1).min(len);
            *items = items[count.min(to)..to].to_vec();
        }
        "sort" => items.sort_unstable(),
        "sort down" => items.sort_unstable_by_key(|item| Reverse(*item)),
        "sort_by" => items.sort_by_key(|item| item % 7),
        "sort_by down" => items.sort_by_key(|item| Reverse(item % 7)),
        "sort_by text" => items.sort_by_key(ToString::to_string),
        "sort_with" => items.sort_by(|a, b| (b % 5).cmp(&(a % 5)).then(a.cmp(b))),
        "distinct" => {
            let mut seen = BTreeSet::new();
            items.retain(|item| seen.insert(*item));
        }
        "distinct_by" => {
            let mut seen = BTreeSet::new();
            items.retain(|item| seen.insert(item % 9));
        }
        _ => return false,
    }
    true
}

/// What a step gives that changes nothing.
fn asked(step: &Step, items: &[i64], others: &[i64]) -> String {
    let one = step.number(0);
    let fits = |item: &&i64| **item % 7 == one % 7;
    let is_fit = |item: &i64| fits(&item);
    let all = || items.iter().copied();
    let halved = |item: &i64| (item % 2 == 0).then_some(item / 2);
    match step.name {
        "contains" => {
            let place = items.iter().position(is_fit);
            format!(
                "{:?}",
                (items.contains(&one), place, items.iter().find(fits))
            )
        }
        "conditions" => {
            let count = items.iter().filter(fits).count();
            format!(
                "{:?}",
                (items.iter().any(is_fit), items.iter().all(is_fit), count)
            )
        }
        "smallest" => {
            // `max` of Rust gives the last one of several that are equal.
            let largest = items.iter().rev().max_by_key(|item| *item % 5);
            let by_key = (items.iter().min_by_key(|item| *item % 5), largest);
            format!("{:?}", (items.iter().min(), items.iter().max(), by_key))
        }
        "sum" => {
            let folded = all().fold(one, |sum, item| (sum * 3 + item) % 1_000_003);
            format!("{:?}", (all().sum::<i64>(), folded))
        }
        "map" => {
            let doubled: Vec<i64> = all().map(|item| item * 2).collect();
            format!(
                "{:?}",
                (doubled, items.iter().filter(fits).collect::<Vec<_>>())
            )
        }
        "filter_map" => {
            let kept: Vec<i64> = items.iter().filter_map(halved).collect();
            format!("{:?}", (kept, items.iter().find_map(halved)))
        }
        "flat_map" => format!(
            "{:?}",
            all().flat_map(|item| [item, -item]).collect::<Vec<_>>()
        ),
        "partition" => format!("{:?}", all().partition::<Vec<i64>, _>(is_fit)),
        "while" => {
            let place = items.iter().position(is_fit).unwrap_or(items.len());
            format!("{:?}", items.split_at(place))
        }
        "zip" => {
            let pairs: Vec<_> = items.iter().zip(others).collect();
            format!(
                "{:?}",
                (pairs, others.iter().enumerate().collect::<Vec<_>>())
            )
        }
        _ => grouped(step, items, others),
    }
}

/// The same for steps that make groups or a text.
fn grouped(step: &Step, items: &[i64], others: &[i64]) -> String {
    let count = step.count(0);
    let mut groups: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    for item in items {
        groups.entry(item % 4).or_default().push(*item);
    }
    let groups: Vec<(i64, Vec<i64>)> = groups.into_iter().collect();
    match step.name {
        "ends" => format!(
            "{:?}",
            (items.len(), items.is_empty(), items.first(), items.last())
        ),
        "get" => format!("{:?}", items.get(count)),
        "group_by" => format!("{groups:?}"),
        "count_by" => {
            let counts: Vec<_> = groups.iter().map(|(key, all)| (key, all.len())).collect();
            let last: Vec<_> = groups
                .iter()
                .map(|(key, all)| (key, all[all.len() - 1]))
                .collect();
            format!("{:?}", (counts, last))
        }
        "chunks" => format!("{:?}", (items.chunks(count + 1).collect::<Vec<_>>(), true)),
        "windows" => format!("{:?}", items.windows(count + 1).collect::<Vec<_>>()),
        "join" => {
            let texts: Vec<String> = items.iter().map(ToString::to_string).collect();
            texts.join("--")
        }
        "order" => format!("{:?}", (items == others, items.cmp(others))),
        "repeat" => format!("{:?}", vec![step.number(0); count % 50]),
        other => panic!("there is no step {other}"),
    }
}
