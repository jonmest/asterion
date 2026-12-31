//! Suggestions for misspelled names.

use std::fmt::Display;
use std::mem;

use asterion_diag::{Fix, Report};
use asterion_syntax::ast::{self, AstNode};
use asterion_syntax::{SyntaxKind, SyntaxToken};

/// Words that people write who know other languages, and what to write instead.
const FOREIGN: &[(&str, &str)] = &[
    ("null", ABSENT),
    ("nil", ABSENT),
    ("undefined", ABSENT),
    ("Null", ABSENT),
    ("console", LINE),
    ("println", LINE),
    ("printf", LINE),
    ("puts", LINE),
    ("format", JOINED),
    ("sprintf", JOINED),
    (
        "f",
        "text with values in it is written without a letter before it, as in `\"${count} apples\"`",
    ),
    ("lambda", CLOSURE),
    ("func", CLOSURE),
    ("function", CLOSURE),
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
        "write `items.len()` for the number of elements, and `text.char_len()` for the number of \
         characters",
    ),
    ("parseInt", READ),
    ("parseFloat", READ),
    ("str", "to make a text of a value, write `\"${value}\"`"),
    (
        "loop",
        "a loop without an end is written `while true { ... }`",
    ),
    (
        "this",
        "there is no `this`: a value that a function works on is one of its parameters, as in `fn \
         area(square: Square) -> i32`",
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
    ("Void", "the type of a function without a result is `Unit`"),
    ("Vec", ARRAY),
];

const ABSENT: &str = "there is no `null`: a value that may be missing is an `Option`, which is \
                      `None` or `Some(value)`";
const LINE: &str = "a line is written with `print_line(...)`";
const JOINED: &str = "text with values in it is written as in `\"${count} apples\"`";
const CLOSURE: &str = "a function without a name is written with `fn`, as in `fn(n) n * 2`";
const ENDS: &str = "a program ends when `main` ends; with `Fail.raise(...)`, `main` prints the \
                    failure and ends with the exit code 1";
const READ: &str = "a number is read with `i32.parse(text)` or `f64.parse(text)`, which can fail";
const EQUAL: &str = "a test compares with `assert(a == b)`, and shows both sides if they differ";
const WHOLE: &str = "whole numbers have types such as `i32`, or `i64` for large ones";
const FRACTION: &str = "numbers with a fraction have the type `f64`";
const ARRAY: &str = "a list of values has the type `Array`, as in `Array[i32]`";

/// What to write instead of a name that another language has.
pub(crate) fn foreign(written: &str) -> Option<&'static str> {
    let found = FOREIGN.iter().find(|(word, _)| *word == written);
    found.map(|(_, advice)| *advice)
}

/// What to do about a name in the value of the `let` that gives it.
pub(crate) fn in_its_own_let(token: &SyntaxToken) -> Option<String> {
    let name = token.text();
    let mut is_in_function = false;
    for node in token.parent_ancestors() {
        is_in_function |= node.kind() == SyntaxKind::ClosureExpr;
        let Some(statement) = ast::LetStmt::cast(node) else {
            continue;
        };
        let given = statement.pattern();
        if given.is_none_or(|pattern| pattern.syntax().text() != name) {
            continue;
        }
        return Some(if is_in_function {
            format!(
                "a function in a `let` cannot call itself: write `fn {name}(...) {{ ... }}` outside of this \
                 function, with a parameter for each variable that it uses"
            )
        } else {
            format!("`{name}` can be used only after the `let` that declares it")
        });
    }
    None
}

/// The type of this language for one of another language, if one is meant most of the time.
const TYPES: &[(&str, &str)] = &[
    ("Int", "i32"),
    ("Integer", "i32"),
    ("Long", "i64"),
    ("Float", "f64"),
    ("Double", "f64"),
    ("Boolean", "Bool"),
    ("Str", "String"),
    ("Text", "String"),
    ("Void", "Unit"),
    ("Vec", "Array"),
];

/// Adds what to write instead of a name that another language has.
pub(crate) fn with_foreign(report: Report, written: &str) -> Report {
    let Some(advice) = foreign(written) else {
        return report;
    };
    let ty = TYPES.iter().find(|(word, _)| *word == written);
    let names: Vec<_> = ty.map(|(_, name)| (*name).to_owned()).into_iter().collect();
    with_names(report.note(advice), written, &names)
}

/// Adds the most similar candidate to a report, if one is similar enough.
pub fn did_you_mean(
    report: Report,
    written: &str,
    candidates: impl Iterator<Item = String>,
) -> Report {
    match similar(written, candidates) {
        Some(name) => {
            let report = report.note(format!("did you mean `{name}`?"));
            with_names(report, written, &[name])
        }
        None => report,
    }
}

/// Offers to write one of `names` instead of `written`, which is at the place of the report.
#[must_use]
pub fn with_names(report: Report, written: &str, names: &[String]) -> Report {
    let place = report.location();
    let fixes = names.iter().map(|name| Fix::rename(place, written, name));
    fixes.fold(report, Report::fix)
}

/// The most names that a message lists when none of them is close to what was written.
const FEW: usize = 10;

/// The most names that a message calls close.
const CLOSE: usize = 3;

/// Words that say too little to connect two names.
const SMALL_WORDS: [&str; 16] = [
    "all", "and", "as", "at", "by", "for", "from", "in", "is", "new", "of", "on", "one", "or",
    "to", "with",
];

/// What to say if no name is close to what was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Listing {
    /// All names, if they are few.
    Few,
    /// Nothing.
    Close,
}

/// Adds what may have been meant by the name `written`, which something with these `names` does not
/// have: a name with almost the same letters, else those with the same words, and else what
/// `listing` says.
// [MOD-32]
#[must_use]
pub fn nearest(report: Report, written: &str, names: &[String], listing: Listing) -> Report {
    let is_upper = |name: &str| name.starts_with(|first: char| first.is_ascii_uppercase());
    let mut names = names.to_vec();
    names.retain(|name| is_upper(name) == is_upper(written));
    names.sort();
    names.dedup();
    if let Some(name) = similar(written, names.iter().cloned()) {
        let report = report.note(format!("did you mean `{name}`?"));
        return with_names(report, written, &[name]);
    }
    let close = with_same_words(written, &names);
    if !close.is_empty() {
        let report = report.note(format!("did you mean {}?", either(&close)));
        return with_names(report, written, &close);
    }
    if listing == Listing::Close || names.is_empty() || names.len() > FEW {
        return report;
    }
    let names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    report.note(format!("it has {}", names.join(", ")))
}

/// Names in a sentence, as `` `a`, `b` or `c` ``.
#[must_use]
pub fn either(names: &[impl Display]) -> String {
    let mut names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    let last = names.pop().unwrap_or_default();
    if names.is_empty() {
        last
    } else {
        format!("{} or {last}", names.join(", "))
    }
}

/// The names that have all the words of `written`, or only words of it: `contains` for
/// `contains_key`, and `read_text` for `read`. If there are too many, there are none.
fn with_same_words(written: &str, names: &[String]) -> Vec<String> {
    let words = |name: &str| name.split('_').map(str::to_owned).collect::<Vec<_>>();
    let wanted = words(written);
    let says_enough = |shorter: &[String]| {
        let mut shorter = shorter.iter();
        shorter.any(|word| word.len() > 1 && !SMALL_WORDS.contains(&&**word))
    };
    let mut close = Vec::new();
    for name in names {
        let own = words(name);
        let (shorter, longer) = if own.len() < wanted.len() {
            (&own, &wanted)
        } else {
            (&wanted, &own)
        };
        if says_enough(shorter) && shorter.iter().all(|word| longer.contains(word)) {
            close.push((longer.len() - shorter.len(), name.clone()));
        }
    }
    let least = close.iter().map(|(more, _)| *more).min();
    close.retain(|(more, _)| Some(*more) == least);
    if close.len() > CLOSE {
        return Vec::new();
    }
    close.into_iter().map(|(_, name)| name).collect()
}

/// The candidate that is `written` with a small typing mistake: one letter, or two in a long name.
pub fn similar(written: &str, candidates: impl Iterator<Item = String>) -> Option<String> {
    // With fewer letters, almost everything is similar.
    let allowed = match written.chars().count() {
        0..3 => 0,
        3..8 => 1,
        _ => 2,
    };
    // `MAX` is a constant in other languages, and not the function `max`.
    let is_lower = |text: &str| text.chars().any(|letter| letter.is_ascii_lowercase());
    let similar = candidates
        .filter(|candidate| candidate != written && is_lower(candidate) == is_lower(written))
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
    use asterion_diag::{Location, Report};
    use asterion_span::{SourceFiles, Span, TextRange};
    use asterion_spec::SpecRule;

    use super::{Listing, distance, nearest, similar};

    #[test]
    fn distance_counts_changes() {
        assert_eq!(distance("order", "order"), 0);
        assert_eq!(distance("orders", "order"), 1);
        assert_eq!(distance("roder", "order"), 1);
        assert_eq!(distance("Order", "order"), 0);
        assert_eq!(distance("", "abc"), 3);
        assert_eq!(distance("kitten", "sitting"), 3);
    }

    fn noted(written: &str, names: &[&str]) -> Vec<String> {
        let place = Location::Text(Span {
            file: SourceFiles::default().add("main.ast", ""),
            range: TextRange::default(),
        });
        let report = Report::new(SpecRule::MOD_24, place, "it is not there");
        let names: Vec<_> = names.iter().map(|name| (*name).to_owned()).collect();
        let report = nearest(report, written, &names, Listing::Few);
        report.notes().to_vec()
    }

    // [MOD-32]
    #[test]
    fn a_name_that_only_looks_alike_is_not_suggested() {
        assert_eq!(similar("cancel", ["channel".to_owned()].into_iter()), None);
        assert_eq!(similar("filled", ["filter".to_owned()].into_iter()), None);
        let typed = similar("channeel", ["channel".to_owned()].into_iter());
        assert_eq!(typed.as_deref(), Some("channel"));
        let typed = similar("ends_wihh", ["ends_with".to_owned()].into_iter());
        assert_eq!(typed.as_deref(), Some("ends_with"));
    }

    // [MOD-32]
    #[test]
    fn a_name_with_the_same_words_is_suggested() {
        let names = ["read_text", "read_bytes", "walk", "is_empty"];
        assert_eq!(
            noted("read", &names),
            ["did you mean `read_bytes` or `read_text`?"]
        );
        assert_eq!(noted("walk_all", &names), ["did you mean `walk`?"]);
        assert_eq!(noted("wlak", &names), ["did you mean `walk`?"]);
        let all = "it has `is_empty`, `read_bytes`, `read_text`, `walk`";
        assert_eq!(noted("is_new", &names), [all]);
        let many: Vec<_> = (0..12).map(|number| format!("f{number}x")).collect();
        let many: Vec<_> = many.iter().map(String::as_str).collect();
        assert_eq!(noted("other", &many), [""; 0]);
    }
}
