//! Suggestions for misspelled names.

use std::mem;

use asterion_diag::Report;

/// Words that people write who know other languages, and what to write instead.
const FOREIGN: &[(&str, &str)] = &[
    ("null", ABSENT),
    ("nil", ABSENT),
    ("undefined", ABSENT),
    ("Null", ABSENT),
    ("println", "a line is written with `print_line(...)`"),
    (
        "printf",
        "a line is written with `print_line(\"${a} and ${b}\")`",
    ),
    ("console", "a line is written with `print_line(...)`"),
    ("assert_eq", EQUAL),
    ("assertEquals", EQUAL),
    ("expect", EQUAL),
    ("exit", ENDS),
    ("quit", ENDS),
    (
        "range",
        "the numbers from 0 to `n - 1` are `0..n`, as in `for i in 0..n`",
    ),
    (
        "len",
        "how many elements there are is `items.len()`, and `text.char_count()` counts characters",
    ),
    ("parseInt", READ),
    ("parseFloat", READ),
    ("str", "the text of a value is `\"${value}\"`"),
    (
        "loop",
        "a loop without an end is written `while true { ... }`",
    ),
    (
        "this",
        "a value that a function works on is one of its parameters",
    ),
    ("Int", WHOLE),
    ("Integer", WHOLE),
    ("int", WHOLE),
    ("Long", "whole numbers with 64 bits have the type `i64`"),
    ("Float", FRACTION),
    ("Double", FRACTION),
    (
        "Number",
        "numbers have types such as `i32` for whole ones and `f64` for ones with a fraction",
    ),
    ("Boolean", "the type of `true` and `false` is `Bool`"),
    ("Str", "text has the type `String`"),
    ("Text", "text has the type `String`"),
    ("Void", "the type of nothing is `Unit`"),
    ("Vec", ARRAY),
    ("Dict", "keys with values have the type `Map`"),
    ("HashMap", "keys with values have the type `Map`"),
];

const ABSENT: &str = "there is no `null`: a value that may be missing is an `Option`, which is \
                      `None` or `Some(value)`";
const ENDS: &str = "a program ends when `main` ends; with `Fail.raise(...)`, `main` prints the \
                    failure and ends with the exit code 1";
const READ: &str = "a number is read with `i32.parse(text)` or `f64.parse(text)`, which can fail";
const EQUAL: &str = "a test compares with `assert(a == b)`, and shows both sides if they differ";
const WHOLE: &str = "whole numbers have types such as `i32`, or `i64` for large ones";
const FRACTION: &str = "numbers with a fraction have the type `f64`";
const ARRAY: &str = "values in a row have the type `Array`, as in `Array[i32]`";

/// What to write instead of a name that another language has.
pub(crate) fn foreign(written: &str) -> Option<&'static str> {
    let found = FOREIGN.iter().find(|(word, _)| *word == written);
    found.map(|(_, advice)| *advice)
}

/// Adds the most similar candidate to a report, if one is similar enough.
pub fn did_you_mean(
    report: Report,
    written: &str,
    candidates: impl Iterator<Item = String>,
) -> Report {
    match similar(written, candidates) {
        Some(name) => report.note(format!("did you mean `{name}`?")),
        None => report,
    }
}

/// The candidate that is most similar to `written`, if one is similar enough.
pub fn similar(written: &str, candidates: impl Iterator<Item = String>) -> Option<String> {
    // With fewer letters, almost everything is similar.
    let length = written.chars().count();
    let allowed = if length < 3 { 0 } else { length.div_ceil(4) };
    let similar = candidates
        .filter(|candidate| candidate != written)
        .map(|candidate| (distance(written, &candidate), candidate))
        .filter(|(distance, _)| *distance <= allowed)
        .min();
    similar.map(|(_, name)| name)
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
