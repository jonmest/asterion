//! Suggestions for misspelled names.

use std::mem;

use asterion_diag::Report;

/// Adds the most similar candidate to a report, if one is similar enough.
pub fn did_you_mean(
    report: Report,
    written: &str,
    candidates: impl Iterator<Item = String>,
) -> Report {
    // With fewer letters, almost everything is similar.
    let length = written.chars().count();
    let allowed = if length < 3 { 0 } else { length.div_ceil(4) };
    let similar = candidates
        .filter(|candidate| candidate != written)
        .map(|candidate| (distance(written, &candidate), candidate))
        .filter(|(distance, _)| *distance <= allowed)
        .min();
    match similar {
        Some((_, name)) => report.note(format!("did you mean `{name}`?")),
        None => report,
    }
}

/// How many letters have to be added, removed, replaced, or swapped with their neighbor. Uppercase
/// and lowercase letters count as the same.
fn distance(left: &str, right: &str) -> usize {
    let left: Vec<_> = left.chars().flat_map(char::to_lowercase).collect();
    let right: Vec<_> = right.chars().flat_map(char::to_lowercase).collect();
    let mut before_previous = Vec::new();
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    for (row, &a) in left.iter().enumerate() {
        let mut current = vec![row + 1];
        for (column, &b) in right.iter().enumerate() {
            let at = |line: &[usize], index: usize| line.get(index).copied().unwrap_or(usize::MAX);
            let replaced = at(&previous, column).saturating_add(usize::from(a != b));
            let removed = at(&previous, column + 1).saturating_add(1);
            let added = at(&current, column).saturating_add(1);
            let mut best = replaced.min(removed).min(added);
            let is_swapped = row > 0
                && column > 0
                && left.get(row - 1) == Some(&b)
                && right.get(column - 1) == Some(&a);
            if is_swapped {
                best = best.min(at(&before_previous, column - 1).saturating_add(1));
            }
            current.push(best);
        }
        before_previous = mem::replace(&mut previous, current);
    }
    previous.last().copied().unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::distance;

    #[test]
    fn distance_counts_changes() {
        assert_eq!(distance("order", "order"), 0);
        assert_eq!(distance("orders", "order"), 1);
        assert_eq!(distance("roder", "order"), 1);
        assert_eq!(distance("Order", "order"), 0);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }
}
