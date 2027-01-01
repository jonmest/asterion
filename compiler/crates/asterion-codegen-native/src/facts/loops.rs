//! The facts at the start of a loop, from its entry and from the end of its body.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::NumberType;
use asterion_mir::{Block, LocalId, Statement};

use super::bounds::CalculationSource;
use super::interval::{Interval, canonical, range_of};
use super::key::{Facts, KeyInfo, TruthSource, ValueKey};
use super::relations::Relations;

/// The smallest range of a number type.
fn full(number: NumberType) -> Option<Interval> {
    range_of(number)
}

/// The locals that a `Set` changes anywhere in a block.
pub(super) fn assigned_in(block: &Block) -> BTreeSet<LocalId> {
    let mut assigned = BTreeSet::new();
    for statement in &block.0 {
        if let Statement::Set(local, _) = statement {
            assigned.insert(*local);
        }
        if let Statement::TrySet {
            changed, result, ..
        }
        | Statement::TryPush {
            changed, result, ..
        } = statement
        {
            assigned.extend([*changed, *result]);
        }
        for inner in asterion_mir::blocks::inner_blocks(statement) {
            assigned.extend(assigned_in(inner));
        }
    }
    assigned
}

/// The arrays that a call anywhere in a block changes in place.
pub(super) fn changed_arrays_in(block: &Block) -> BTreeSet<LocalId> {
    let mut changed = BTreeSet::new();
    for statement in &block.0 {
        if let Statement::Let(_, value) = statement
            && let Some(array) = asterion_mir::ownership::changes_argument(value)
        {
            changed.insert(array);
        }
        if let Statement::TrySet { array, .. } | Statement::TryPush { array, .. } = statement {
            changed.insert(*array);
        }
        for inner in asterion_mir::blocks::inner_blocks(statement) {
            changed.extend(changed_arrays_in(inner));
        }
    }
    changed
}

/// The facts at the start of a loop, with keys of their own for the locals that its body sets.
pub(super) fn header_for_loop(
    entry: &Facts,
    assigned: &BTreeSet<LocalId>,
    arrays: &BTreeSet<LocalId>,
) -> (Facts, BTreeSet<ValueKey>) {
    let mut header = entry.clone();
    for array in arrays {
        if let Some(key) = header.key_of(*array) {
            header.changed_array(key);
        }
    }
    let mut keys = BTreeSet::new();
    for local in assigned {
        let Some(old) = header.key_of(*local) else {
            continue;
        };
        let old_info = header.info.get(old.0).cloned().unwrap_or_default();
        let key = header.fresh_key();
        let info = initial_info(&old_info, old);
        if let Some(slot) = header.info.get_mut(key.0) {
            *slot = info;
        }
        header.set_local(*local, key);
        keys.insert(key);
    }
    (header, keys)
}

/// The facts that an entry value gives to its loop key.
fn initial_info(info: &KeyInfo, old: ValueKey) -> KeyInfo {
    KeyInfo {
        constant: info.constant,
        range: info.range,
        truth: info.truth.filter(|truth| !truth_mentions(*truth, old)),
        length: info.length.filter(|key| *key != old),
        calculation: info
            .calculation
            .and_then(|source| (source.left != old && source.right != old).then_some(source)),
        lower: info.lower,
        upper: info.upper,
        relations: Relations::default(),
    }
}

/// Whether a truth is about a key.
fn truth_mentions(truth: TruthSource, key: ValueKey) -> bool {
    match truth {
        TruthSource::Number { left, right, .. } | TruthSource::Word { left, right, .. } => {
            left == key || right == key
        }
        TruthSource::Not(operand) => operand == key,
    }
}

/// What all the ways from the entry and from the back edges of a loop know.
pub(super) fn join_header(header: &Facts, ways: &[Facts], stable: usize) -> Facts {
    let mut result = header.clone();
    let mut joined: BTreeMap<ValueKey, KeyInfo> = BTreeMap::new();
    let count = header.locals.len();
    for position in 0..count {
        let Some(own) = header.locals.get(position).copied() else {
            continue;
        };
        let Some(start) = header.info.get(own.0).cloned() else {
            continue;
        };
        let slot = joined.entry(own).or_insert(start);
        for way in ways {
            let Some(other) = way.locals.get(position).copied() else {
                continue;
            };
            let Some(info) = way.info.get(other.0) else {
                continue;
            };
            let safe = sanitize(info, stable);
            *slot = join_info(slot, &safe);
        }
    }
    for (key, info) in joined {
        if result.info.get(key.0) != Some(&info)
            && let Some(slot) = result.info.get_mut(key.0)
        {
            *slot = info;
        }
    }
    result.recent = header.recent.clone();
    result
}

/// A way's facts, without the facts about values that end at the loop body's edge.
fn sanitize(info: &KeyInfo, stable: usize) -> KeyInfo {
    let mut safe = info.clone();
    safe.truth = safe.truth.filter(|truth| truth_older_than(*truth, stable));
    safe.length = safe.length.filter(|key| key.0 < stable);
    safe.calculation = safe
        .calculation
        .filter(|source: &CalculationSource| source.left.0 < stable && source.right.0 < stable);
    safe.relations.retain_below(stable);
    safe
}

/// Whether a truth only names keys that are old enough to outlive the loop body.
fn truth_older_than(truth: TruthSource, stable: usize) -> bool {
    match truth {
        TruthSource::Number { left, right, .. } | TruthSource::Word { left, right, .. } => {
            left.0 < stable && right.0 < stable
        }
        TruthSource::Not(operand) => operand.0 < stable,
    }
}

/// What one value is on both ways, with the bounds of the back edge for a loop.
fn join_info(a: &KeyInfo, b: &KeyInfo) -> KeyInfo {
    let same_constant = a.constant.is_some() && a.constant == b.constant;
    let (constant, range) = joined_range(a, b, same_constant);
    KeyInfo {
        constant,
        range,
        truth: (a.truth == b.truth).then_some(a.truth).flatten(),
        length: (a.length == b.length).then_some(a.length).flatten(),
        calculation: (a.calculation == b.calculation)
            .then_some(a.calculation)
            .flatten(),
        lower: (a.lower == b.lower).then_some(a.lower).flatten(),
        upper: (a.upper == b.upper).then_some(a.upper).flatten(),
        relations: a.relations.known_to_both(&b.relations),
    }
}

/// The range and constant that two ways have of one value.
fn joined_range(
    a: &KeyInfo,
    b: &KeyInfo,
    same_constant: bool,
) -> (Option<u64>, Option<super::key::KnownRange>) {
    let Some(number) = join_type(a, b) else {
        return (
            same_constant.then_some(a.constant).flatten(),
            a.range.filter(|_| same_constant),
        );
    };
    let Some(full) = full(number) else {
        return (same_constant.then_some(a.constant).flatten(), None);
    };
    let left = Facts::interval_of(a, number).unwrap_or(full);
    let mut right = Facts::interval_of(b, number).unwrap_or(full);
    if !same_constant {
        if let Some(lower) = b.lower.filter(|bound| bound.number == number) {
            right.low = lower.value.clamp(full.low, full.high);
        }
        if let Some(upper) = b.upper.filter(|bound| bound.number == number) {
            right.high = upper.value.clamp(full.low, full.high);
        }
        if right.low > right.high {
            right = Facts::interval_of(b, number).unwrap_or(full);
        }
    }
    let union = Interval {
        low: left.low.min(right.low),
        high: left.high.max(right.high),
    };
    if union.is_empty() || union.low > union.high {
        if same_constant {
            return (a.constant, a.range);
        }
        return (None, None);
    }
    if union.low == full.low && union.high == full.high {
        return (None, None);
    }
    if union.low == union.high
        && let Some(raw) = canonical(number, union.low)
    {
        return (
            Some(raw),
            Some(super::key::KnownRange {
                number,
                interval: union,
            }),
        );
    }
    (
        None,
        Some(super::key::KnownRange {
            number,
            interval: union,
        }),
    )
}

/// The number type of the facts of two ways, if they agree.
fn join_type(a: &KeyInfo, b: &KeyInfo) -> Option<NumberType> {
    let candidates = [
        a.range.map(|known| known.number),
        b.range.map(|known| known.number),
        a.lower.map(|bound| bound.number),
        a.upper.map(|bound| bound.number),
        b.lower.map(|bound| bound.number),
        b.upper.map(|bound| bound.number),
    ];
    let mut found = None;
    for number in candidates.into_iter().flatten() {
        match found {
            Some(old) if old != number => return None,
            Some(_) => {}
            None => found = Some(number),
        }
    }
    found
}

/// The facts of a loop whose start did not settle, with the changed values unknown.
pub(super) fn top_header(header: &Facts, keys: &BTreeSet<ValueKey>) -> Facts {
    let mut top = header.clone();
    for key in keys {
        if let Some(info) = top.info.get_mut(key.0) {
            *info = KeyInfo::default();
        }
    }
    top.recent = None;
    top
}
