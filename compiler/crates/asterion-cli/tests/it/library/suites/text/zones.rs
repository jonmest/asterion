//! Time zones: every change of every zone from 1850 to 2060, from the same release of the database
//! that the library has (`jiff-tzdb` in `compiler/runtime/Cargo.lock`), as Python reads it. A page
//! asks the browser, which has a release of its own, so this is for native programs only.

use std::collections::BTreeMap;

use crate::library::suites::cases::{Case, Right};
use crate::library::suites::program::Target;
use crate::library::suites::report::{self, Suite};
use crate::library::suites::upstream;

/// A moment at which the clocks change, and what the zone is ahead of UTC before and after it.
struct Change {
    at: i64,
    before: i64,
    after: i64,
}

fn suite() -> Suite {
    let text = upstream::text("zones/changes.txt");
    let zones: BTreeMap<&str, Vec<Change>> = lines(&text)
        .map(|(name, changes)| (name, changes_of(changes)))
        .collect();
    let mut cases = Vec::new();
    for (name, changes) in &zones {
        cases.push(offsets(name, changes));
        cases.extend(shown(name, changes));
    }
    let links = upstream::text("zones/links.txt");
    let known = lines(&links).collect::<BTreeMap<_, _>>();
    for name in known.keys() {
        let mut target = known[name];
        while let Some(next) = known.get(target) {
            target = next;
        }
        cases.push(offsets(name, &zones[target]));
    }
    let wrong = [
        "",
        "Europe/Atlantis",
        "europe/stockholm",
        "../UTC",
        "Europe",
        "UTC+1",
        "CEST",
    ];
    let wrong = wrong.map(|name| {
        let fields: [&[u8]; 3] = [b"offsets", name.as_bytes(), b"0"];
        Case::new(format!("{name:?} is no zone"), &fields, Right::Refused)
    });
    cases.extend(wrong);
    Suite {
        name: "zones",
        in_pages: false,
        cases,
    }
}

fn lines(text: &str) -> impl Iterator<Item = (&str, &str)> {
    let lines = text.lines().filter(|line| !line.starts_with('#'));
    lines.map(|line| line.split_once(' ').unwrap())
}

fn changes_of(text: &str) -> Vec<Change> {
    let mut words = text.split(' ');
    let mut before = words.next().unwrap().parse().unwrap();
    let mut changes = Vec::new();
    for word in words {
        let (at, after) = word.split_once(':').unwrap();
        let after = after.parse().unwrap();
        let at = at.parse().unwrap();
        changes.push(Change { at, before, after });
        before = after;
    }
    // A zone that never changes is asked at one moment.
    if changes.is_empty() {
        changes.push(Change {
            at: 0,
            before,
            after: before,
        });
    }
    changes
}

/// The offset one second before each change, and at it.
fn offsets(name: &str, changes: &[Change]) -> Case {
    let mut asked = Vec::new();
    let mut right = Vec::new();
    for change in changes {
        asked.extend([(change.at - 1).to_string(), change.at.to_string()]);
        right.extend([change.before.to_string(), change.after.to_string()]);
    }
    let asked = asked.join(" ");
    let check = move |text: &str| {
        let mut pairs = text.split(' ').zip(&right).zip(asked.split(' '));
        let wrong = pairs.find(|((given, right), _)| given != right);
        wrong.map(|((given, right), at)| format!("is {given} ahead of UTC at {at}, not {right}"))
    };
    let mut fields = vec![b"offsets".to_vec(), name.as_bytes().to_vec()];
    fields.push(join(
        changes.iter().flat_map(|change| [change.at - 1, change.at]),
    ));
    Case {
        name: name.to_owned(),
        fields,
        right: Right::Checked(Box::new(check)),
    }
}

/// Since 1970, the moments at which the clocks show a time in the middle of what they skip or show twice.
fn shown(name: &str, changes: &[Change]) -> Option<Case> {
    let later = changes
        .iter()
        .filter(|change| change.at > 0 && change.before.abs_diff(change.after) < 12 * 3600);
    let later: Vec<&Change> = later
        .filter(|change| change.before != change.after)
        .collect();
    let asked = later
        .iter()
        .map(|change| change.at + i64::midpoint(change.before, change.after));
    let right = later.iter().zip(asked.clone()).map(|(change, shown)| {
        if change.after > change.before {
            String::new()
        } else {
            format!("{},{}", shown - change.before, shown - change.after)
        }
    });
    let right: Vec<String> = right.collect();
    let fields = [b"shown".to_vec(), name.as_bytes().to_vec(), join(asked)];
    (!later.is_empty()).then(|| Case {
        name: format!("{name} shown"),
        fields: fields.into(),
        right: Right::Text(right.join(" ")),
    })
}

fn join(numbers: impl Iterator<Item = i64>) -> Vec<u8> {
    let texts: Vec<String> = numbers.map(|number| number.to_string()).collect();
    texts.join(" ").into_bytes()
}

#[test]
fn zones_in_native_programs() {
    report::check(&suite(), Target::Native);
}
