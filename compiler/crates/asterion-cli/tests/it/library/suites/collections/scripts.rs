//! Makes the scripts, and compares each step of one with its model.

use std::env;

use super::{arrays, maps, sets, texts};
use crate::library::suites::cases::{self, Case, Right};
use crate::library::suites::chance::Chance;
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};

/// How many scripts there are of each kind. `ASTERION_SCRIPTS` runs another number of them.
const SCRIPTS: usize = 200;

/// A step of a script: its name, and its arguments.
pub(super) struct Step {
    pub(super) name: &'static str,
    pub(super) arguments: Vec<String>,
}

impl Step {
    /// An argument that is a number, or 0 if it is none.
    pub(super) fn number(&self, at: usize) -> i64 {
        let text = self.arguments.get(at);
        text.and_then(|text| text.parse().ok()).unwrap_or(0)
    }

    /// An argument that is a count.
    pub(super) fn count(&self, at: usize) -> usize {
        usize::try_from(self.number(at)).unwrap_or(0)
    }

    pub(super) fn text(&self, at: usize) -> &str {
        self.arguments.get(at).map_or("", String::as_str)
    }
}

/// What is right for each step of a script.
type Model = fn(&[Step]) -> Vec<String>;

/// How the steps of a kind of script are made, and what is right for them.
pub(super) struct Kind {
    pub(super) name: &'static str,
    /// The most steps in a script.
    pub(super) most: usize,
    pub(super) names: &'static [&'static str],
    pub(super) arguments: fn(&mut Chance, &str) -> Vec<String>,
    pub(super) model: Model,
}

fn suite() -> Suite {
    let kinds = [
        arrays::KIND,
        maps::NUMBERS,
        maps::TEXTS,
        sets::KIND,
        texts::KIND,
    ];
    // The same scripts on other keys, and on the sorted types.
    let others = [
        Kind {
            name: "maps of pairs",
            ..maps::NUMBERS
        },
        Kind {
            name: "maps of own keys",
            ..maps::NUMBERS
        },
        Kind {
            name: "sorted maps of numbers",
            ..maps::NUMBERS
        },
        Kind {
            name: "sorted maps of texts",
            ..maps::TEXTS
        },
        Kind {
            name: "sorted sets",
            ..sets::KIND
        },
    ];
    let mut chance = Chance::new(91);
    let mut all = Vec::new();
    let count = env::var_os("ASTERION_SCRIPTS").and_then(|count| count.to_str()?.parse().ok());
    let count = count.unwrap_or(SCRIPTS);
    let kinds = kinds.iter().map(|kind| (kind, count));
    for (kind, count) in kinds.chain(others.iter().map(|kind| (kind, count / 4))) {
        for index in 0..count {
            all.push(case(kind, index, &mut chance));
        }
    }
    Suite {
        name: "collections",
        in_pages: true,
        cases: all,
    }
}

fn case(kind: &Kind, index: usize, chance: &mut Chance) -> Case {
    let count = 1 + chance.below(kind.most);
    let steps: Vec<Step> = (0..count)
        .map(|_| {
            let name = kind.names[chance.below(kind.names.len())];
            let arguments = (kind.arguments)(chance, name);
            Step { name, arguments }
        })
        .collect();
    let mut fields = vec![kind.name.as_bytes().to_vec()];
    let written = steps.iter().map(|step| {
        let mut parts = vec![step.name];
        parts.extend(step.arguments.iter().map(String::as_str));
        parts.join("\u{1}")
    });
    let written: Vec<String> = written.collect();
    fields.extend(written.iter().map(|step| step.as_bytes().to_vec()));
    let answers = (kind.model)(&steps);
    let check = move |given: &str| {
        let given: Vec<&str> = given.split('\u{2}').collect();
        let mut places = answers.iter().zip(&written).enumerate();
        places.find_map(|(at, (right, step))| {
            let ours = given.get(at).copied().unwrap_or("nothing");
            let problem = cases::different(ours, right)?;
            Some(format!("step {at} {step:?} {problem}"))
        })
    };
    Case {
        name: format!("{} {index}", kind.name),
        fields,
        right: Right::Checked(Box::new(check)),
    }
}

/// Numbers as arguments: small ones, so that equal ones come often.
pub(super) fn numbers(chance: &mut Chance, most: usize) -> Vec<String> {
    let number = |chance: &mut Chance| chance.below(most).to_string();
    vec![number(chance), number(chance), number(chance)]
}

#[test]
fn collections_in_native_programs() {
    report::check(&suite(), Target::Native);
}

#[test]
fn collections_in_a_page() {
    report::check(&suite(), Target::Browser);
}
