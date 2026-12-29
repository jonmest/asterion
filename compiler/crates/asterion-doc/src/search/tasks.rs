//! What people want to do, in their words, and where it is done (CMD-06). The list is `stdlib/tasks.txt`.

use crate::search::words;

const TASKS: &str = include_str!("../../../../../stdlib/tasks.txt");

/// What somebody wants to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Task {
    /// Where to look, the first place first. Empty if the library has nothing for it.
    pub(super) names: Vec<&'static str>,
    /// What to know about it.
    pub(super) note: Option<&'static str>,
}

/// The task that these words are about: the one with the most words in common of those that have no others, and of
/// several the one that has them in the same order, so that `date to text` is not `text to date`. Half of what is asked
/// has to be in it, so that one word of a long question does not decide.
pub(super) fn about(asked: &[String]) -> Option<Task> {
    let mut best: Option<(usize, bool, Task)> = None;
    for (phrases, task) in all() {
        for phrase in phrases {
            let words = words::of(phrase);
            let fits = words.iter().all(|word| asked.contains(word));
            if !fits || words.len() * 2 < asked.len() {
                continue;
            }
            let mut rest = asked.iter();
            let is_in_order = words.iter().all(|word| rest.any(|other| other == word));
            let is_better = best.as_ref().is_none_or(|(count, was_in_order, _)| {
                (words.len(), is_in_order) > (*count, *was_in_order)
            });
            if is_better {
                best = Some((words.len(), is_in_order, task.clone()));
            }
        }
    }
    best.map(|(_, _, task)| task)
}

/// The task that has exactly this phrase.
pub(super) fn called(phrase: &str) -> Option<Task> {
    let mut all = all().filter(|(phrases, _)| phrases.contains(&phrase));
    all.next().map(|(_, task)| task)
}

/// Each line: what people say, `:`, the names, and after ` - ` the note.
fn all() -> impl Iterator<Item = (Vec<&'static str>, Task)> {
    let lines = TASKS
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    lines.filter_map(|line| {
        let (phrases, rest) = line.split_once(": ")?;
        let (names, note) = match rest.split_once("- ") {
            Some((names, note)) => (names, Some(note)),
            None => (rest, None),
        };
        let names = names.split(", ").map(str::trim);
        let task = Task {
            names: names.filter(|name| !name.is_empty()).collect(),
            note,
        };
        Some((phrases.split(", ").collect(), task))
    })
}
