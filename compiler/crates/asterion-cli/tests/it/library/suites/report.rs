//! Compares what a suite gives with the lists beside it.

use std::collections::BTreeSet;
use std::env;
use std::fmt::Write;
use std::path::Path;

use crate::files::folder;

use super::cases::{Answer, Case, HANGS};
use super::lists::{self, Listed};
use super::program::{self, Target};

/// The cases of one format.
pub(crate) struct Suite {
    /// The folder in `tests/suites`.
    pub(crate) name: &'static str,
    /// Whether a page can use the module as well.
    pub(crate) in_pages: bool,
    pub(crate) cases: Vec<Case>,
}

/// Runs a suite. It fails if a case is wrong that is not in `fails.txt`, if a case there is right,
/// and if one of `refused.txt` is not refused.
///
/// With `ASTERION_SUITES=write`, it writes `fails.txt` instead.
pub(crate) fn check(suite: &Suite, target: Target) {
    let program = program::build(suite.name, target);
    let fails = lists::read(suite.name, "fails.txt");
    let hangs = |name: &str| {
        fails
            .get(name)
            .is_some_and(|reason| reason.ends_with(HANGS))
    };
    let answers = program::answers(&program, target, &suite.cases, hangs);
    compare(suite, target, &answers, &program);
}

/// Does what `check` says with answers that are there already. `program` is what gave them.
pub(crate) fn compare(suite: &Suite, target: Target, answers: &[Answer], program: &Path) {
    let fails = lists::read(suite.name, "fails.txt");
    let refused = Refused::read(suite.name, target);
    let found = Found::new(&suite.cases, answers, &refused);
    let line = format!(
        "| {} | {} | {} | {} | {} | {} |\n",
        suite.name,
        target.name(),
        suite.cases.len(),
        suite.cases.len() - found.wrong.len() - found.refused,
        found.wrong.len(),
        found.refused,
    );
    folder::write(&program.with_file_name("result.txt"), &line);
    if env::var_os("ASTERION_SUITES").is_some_and(|value| value == "write") {
        let renewed = found.renewed(&fails, target, suite);
        lists::write_fails(suite.name, &renewed);
        return;
    }
    let problems = found.differences(&fails, target);
    assert!(problems.is_empty(), "{line}{problems}");
}

/// Whether the reason of a line speaks of this target: all do but those that begin with the name of
/// the other one in brackets.
fn applies(reason: &str, target: Target) -> bool {
    !reason.starts_with(&format!("[{}]", target.other().name()))
}

/// The lines of `refused.txt` for a target. A `*` in one stands for any text.
struct Refused(Vec<String>);

impl Refused {
    fn read(suite: &str, target: Target) -> Self {
        let lines = lists::read(suite, "refused.txt").into_iter();
        let lines = lines.filter(|(_, reason)| applies(reason, target));
        Self(lines.map(|(name, _)| name).collect())
    }

    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|pattern| lists::fits(pattern, name))
    }
}

/// What a run gave.
struct Found {
    names: BTreeSet<String>,
    /// The cases that are wrong, with what is wrong.
    wrong: Listed,
    /// How many are refused on purpose.
    refused: usize,
}

impl Found {
    fn new(cases: &[Case], answers: &[Answer], refused: &Refused) -> Self {
        let mut names = BTreeSet::new();
        let mut wrong = Listed::new();
        let mut count = 0;
        for (case, answer) in cases.iter().zip(answers) {
            assert!(
                names.insert(case.name.clone()),
                "{} is there twice",
                case.name
            );
            let problem = match (refused.has(&case.name), answer) {
                (true, Answer::Refused(_)) => {
                    count += 1;
                    None
                }
                (true, Answer::Ok(_)) => Some("is taken, though `refused.txt` has it".to_owned()),
                _ => case.problem(answer),
            };
            if let Some(problem) = problem {
                wrong.insert(case.name.clone(), problem);
            }
        }
        for pattern in &refused.0 {
            let is_used = names.iter().any(|name| lists::fits(pattern, name));
            assert!(is_used, "refused.txt: there is no case {pattern}");
        }
        Self {
            names,
            wrong,
            refused: count,
        }
    }

    fn differences(&self, fails: &Listed, target: Target) -> String {
        let mut text = String::new();
        for (name, problem) in &self.wrong {
            let listed = fails.get(name);
            if !listed.is_some_and(|reason| applies(reason, target)) {
                writeln!(text, "{name} -- {problem}").unwrap();
            }
        }
        for (name, reason) in fails {
            if !self.names.contains(name) {
                writeln!(text, "{name}: fails.txt has it, and the suite does not").unwrap();
            } else if !self.wrong.contains_key(name) && applies(reason, target) {
                writeln!(text, "{name}: passes now, so take it out of fails.txt").unwrap();
            }
        }
        text
    }

    /// The list with what was found. Reasons that are there stay, and a line that is right for one
    /// target only gets its name.
    fn renewed(&self, fails: &Listed, target: Target, suite: &Suite) -> Listed {
        let mine = format!("[{}] ", target.name());
        let other = format!("[{}] ", target.other().name());
        let mut renewed = Listed::new();
        for (name, reason) in fails.iter().filter(|(name, _)| self.names.contains(*name)) {
            let is_wrong = self.wrong.contains_key(name);
            let reason = if is_wrong {
                reason.strip_prefix(&other).unwrap_or(reason).to_owned()
            } else if reason.starts_with(&other) {
                reason.clone()
            } else if suite.in_pages && !reason.starts_with(&mine) {
                format!("{other}{reason}")
            } else {
                continue;
            };
            renewed.insert(name.clone(), reason);
        }
        for (name, problem) in &self.wrong {
            let mark = if suite.in_pages { &mine } else { "" };
            let line = renewed.entry(name.clone());
            line.or_insert_with(|| format!("{mark}{problem}"));
        }
        renewed
    }
}
