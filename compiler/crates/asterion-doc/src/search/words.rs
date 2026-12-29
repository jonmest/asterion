//! The words that people search for, and how well a name and its comment fit them.

use std::cmp::Reverse;

use crate::modules::Role;
use crate::search::found::Found;

/// Words that say nothing about what somebody looks for.
const EMPTY: [&str; 36] = [
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "be",
    "by",
    "can",
    "do",
    "does",
    "for",
    "from",
    "how",
    "i",
    "in",
    "into",
    "is",
    "it",
    "me",
    "my",
    "of",
    "on",
    "one",
    "or",
    "some",
    "something",
    "that",
    "the",
    "this",
    "to",
    "use",
    "using",
    "want",
    "what",
    "with",
];

/// The words of a text in the form in which they are compared, without those that say nothing. If it has no
/// others, all of them.
pub(super) fn of(text: &str) -> Vec<String> {
    let parts = text.split(|letter: char| !letter.is_alphanumeric());
    let parts = parts.filter(|part| !part.is_empty()).map(str::to_lowercase);
    let all: Vec<_> = parts.collect();
    let telling = all.iter().filter(|word| !EMPTY.contains(&&***word));
    let telling: Vec<_> = telling.map(|word| stem(word)).collect();
    if telling.is_empty() {
        return all.iter().map(|word| stem(word)).collect();
    }
    telling
}

/// A word without its end, so that `files` is `file`, and `logging` is `log`.
fn stem(word: &str) -> String {
    let mut word = word.to_owned();
    if let Some(start) = word.strip_suffix("ing").filter(|start| start.len() > 3) {
        let mut letters = start.chars().rev();
        let (last, before) = (letters.next(), letters.next());
        let is_double = last == before && last.is_some_and(|last| !"ls".contains(last));
        let end = start.len() - usize::from(is_double);
        word = start.get(..end).unwrap_or(start).to_owned();
    } else if word.len() > 3 && word.ends_with('s') && !word.ends_with("ss") {
        word.pop();
    }
    if word.len() > 3 && word.ends_with('e') {
        word.pop();
    } else if word.len() > 3 && word.ends_with('y') {
        word.pop();
        word.push('i');
    }
    word
}

/// The words in a name, such as `http` and `error` in `HttpError`.
fn of_name(name: &str) -> Vec<String> {
    let mut apart = String::new();
    let mut was_small = false;
    for letter in name.chars() {
        if letter.is_uppercase() && was_small {
            apart.push(' ');
        }
        was_small = letter.is_lowercase() || letter.is_ascii_digit();
        apart.push(if letter == '_' { ' ' } else { letter });
    }
    of(&apart)
}

/// How well something fits some words.
pub(super) struct Rank {
    /// How many of them it has.
    has: usize,
    /// More for a word in the name than for one in the comment.
    score: usize,
    /// How many of them are in the name.
    in_name: usize,
    /// What only a handler of an effect needs comes after the others that fit as well.
    is_inner: bool,
    /// How many other words are in the name.
    others: usize,
}

impl Rank {
    /// `None` if it has none of them.
    pub(super) fn of(found: &Found<'_>, words: &[String]) -> Option<Self> {
        let name = of_name(&found.name());
        let path = of_name(&found.module().path);
        let more = found.other_names().iter().flat_map(|other| {
            let mut words = of_name(other);
            words.extend(of(other));
            words
        });
        let more: Vec<_> = more.collect();
        let comment = found.comment();
        let first = comment.split("\n\n").next().unwrap_or_default();
        let (first, comment) = (of(first), of(comment));
        let mut rank = Self {
            has: 0,
            score: 0,
            in_name: 0,
            is_inner: false,
            others: 0,
        };
        for word in words {
            let begins = |part: &String| word.len() > 2 && part.starts_with(word.as_str());
            let (score, in_name) = if name.contains(word) || more.contains(word) {
                (8, 1)
            } else if path.contains(word) {
                (5, 0)
            } else if name.iter().any(begins) {
                (4, 1)
            } else if first.contains(word) {
                (3, 0)
            } else if comment.contains(word) {
                (1, 0)
            } else {
                continue;
            };
            rank.has += 1;
            rank.score += score;
            rank.in_name += in_name;
        }
        rank.is_inner = match found {
            Found::Module(_) => false,
            Found::Item(_, item) => item.is_for_handlers(),
            Found::Member(_, _, member) => member.role == Role::ForHandlers,
        };
        rank.others = name.iter().filter(|part| !words.contains(part)).count();
        (rank.has > 0).then_some(rank)
    }

    pub(super) fn has_all(&self, words: &[String]) -> bool {
        self.has == words.len()
    }

    /// Whether it has all of the words, or more than half of them and one in its name.
    pub(super) fn is_near(&self, words: &[String]) -> bool {
        self.has_all(words) || (self.has * 2 > words.len() && self.in_name > 0)
    }

    /// The smallest one fits best.
    pub(super) fn key(&self) -> (Reverse<usize>, bool, usize) {
        (Reverse(self.score), self.is_inner, self.others)
    }
}

#[cfg(test)]
mod tests {
    use super::{of, of_name};

    #[test]
    fn words_are_compared_without_their_ends() {
        assert_eq!(of("How do I read files?"), of("reading a file"));
        assert_eq!(of("logging"), of("logs"));
        assert_eq!(of("queries"), of("query"));
        assert_eq!(of("string"), ["string"]);
        assert_eq!(of("caching"), of("cache"));
        // A name of nothing else is still one.
        assert_eq!(of("to"), ["to"]);
        assert_eq!(
            of_name("HttpError.read_text"),
            ["http", "error", "read", "text"]
        );
    }
}
