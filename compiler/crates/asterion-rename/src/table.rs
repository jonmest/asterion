//! The table of old and new names.
//!
//! ```text
//! std/clock.{Clock Time} -> std/time.*
//! std/clock.at -> std/time.clock_at
//! std/clock.Clock.nanos !> std/time.Clock.elapsed   # gives a Duration
//! std/clock.checked_seconds -> -   # an `if` before it
//! label std/clock.at span: -> after:
//! ```
//!
//! With `->` the program does everything, and with `!>` a person looks at each place. `-` is a name
//! that is gone. `stdlib/moved.txt` has the same form, for messages (MOD-42).

use std::collections::{BTreeMap, BTreeSet};

use crate::request::Result;

/// The types for whole numbers, for which one line can stand.
const INTEGERS: [&str; 9] = [
    "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize",
];

/// Where a name is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) module: String,
    /// The type, effect, or trait that it belongs to.
    pub(crate) owner: Option<String>,
    pub(crate) name: String,
}

/// What a line says about one old name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Line {
    /// `None` if it is gone.
    pub(crate) target: Option<Target>,
    /// What a person has to know, if one is needed.
    pub(crate) by_hand: Option<String>,
}

/// The old names, each as `std/clock.at` or `std/clock.Clock.nanos`. The last part is `*` in lines that
/// are about everything inside.
#[derive(Debug, Default)]
pub(crate) struct Table {
    lines: BTreeMap<String, Line>,
    /// The new labels by function and old label.
    labels: BTreeMap<(String, String), String>,
    /// The words of the old names and modules.
    words: BTreeSet<String>,
    /// The lines that it does not understand.
    pub(crate) unknown: Vec<String>,
}

impl Table {
    /// Reads the lines about the modules `only`, or all of them.
    pub(crate) fn parse(text: &str, only: &BTreeSet<String>) -> Result<Self> {
        let mut table = Self::default();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with("derived ") {
                table.unknown.push(line.to_owned());
                continue;
            }
            let read = match line.strip_prefix("label ") {
                Some(label) => table.label(label, only),
                None => table.names(line, only),
            };
            read.ok_or_else(|| format!("line {} of the table: cannot read `{line}`", number + 1))?;
        }
        Ok(table)
    }

    /// `std/csv.field name: -> column:`
    fn label(&mut self, line: &str, only: &BTreeSet<String>) -> Option<()> {
        let (old, new) = line.split_once(" -> ")?;
        let (function, label) = old.split_once(' ')?;
        let label = label.trim().strip_suffix(':')?;
        let new = new.trim().strip_suffix(':')?;
        if is_wanted(function.split('.').next()?, only) {
            let old = (function.to_owned(), label.to_owned());
            self.labels.insert(old, new.to_owned());
        }
        Some(())
    }

    fn names(&mut self, line: &str, only: &BTreeSet<String>) -> Option<()> {
        let (line, why) = match line.split_once(" # ") {
            Some((line, why)) => (line, why.trim()),
            None => (line, ""),
        };
        let needs_person = line.contains(" !> ");
        let (old, new) = line
            .split_once(" -> ")
            .or_else(|| line.split_once(" !> "))?;
        let (module, names) = old.trim().split_once('.')?;
        let modules: Vec<String> = if module == "std/INT" {
            INTEGERS.iter().map(|name| format!("std/{name}")).collect()
        } else {
            vec![module.to_owned()]
        };
        let new = new.trim();
        let by_hand = (needs_person || new == "-").then(|| why.to_owned());
        let modules = modules.iter().filter(|module| is_wanted(module, only));
        for module in modules {
            for name in expanded(names)? {
                let line = Line {
                    target: if new == "-" {
                        None
                    } else {
                        Some(target(new, &name)?)
                    },
                    by_hand: by_hand.clone(),
                };
                let words = module.split('/').chain(name.split('.')).skip(1);
                self.words.extend(words.map(str::to_owned));
                self.lines.insert(format!("{module}.{name}"), line);
            }
        }
        Some(())
    }

    /// What is said about a name at the top level of a module.
    pub(crate) fn name(&self, module: &str, name: &str) -> Option<Line> {
        self.line(module, name)
    }

    /// What is said about a variant, field, or operation.
    pub(crate) fn member(&self, module: &str, owner: &str, name: &str) -> Option<Line> {
        self.line(&format!("{module}.{owner}"), name)
    }

    /// The line about one name inside of something, or the one about everything inside.
    fn line(&self, of: &str, name: &str) -> Option<Line> {
        if let Some(line) = self.lines.get(&format!("{of}.{name}")) {
            return Some(line.clone());
        }
        let mut line = self.lines.get(&format!("{of}.*"))?.clone();
        if let Some(target) = &mut line.target {
            target.name = target.name.replace('*', name);
        }
        Some(line)
    }

    /// The new label of a parameter.
    pub(crate) fn label_of(&self, module: &str, function: &str, label: &str) -> Option<&str> {
        let function = format!("{module}.{function}");
        let new = self.labels.get(&(function, label.to_owned()));
        new.map(String::as_str)
    }

    /// Whether a word is the last part of an old name, or the name of an old module.
    pub(crate) fn has_word(&self, word: &str) -> bool {
        self.words.contains(word)
    }

    /// The module that has most of the names of an old one.
    pub(crate) fn most_of(&self, module: &str) -> Option<&str> {
        let most = self.modules_with(module).into_iter();
        most.max_by_key(|(_, count)| *count)
            .map(|(module, _)| module)
    }

    /// The module that has all names of an old one which are somewhere now.
    pub(crate) fn only_of(&self, module: &str) -> Option<&str> {
        let mut modules = self.modules_with(module).into_keys();
        modules.next().filter(|_| modules.next().is_none())
    }

    /// The modules that have names of an old one, with how many.
    fn modules_with(&self, module: &str) -> BTreeMap<&str, usize> {
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for (name, line) in &self.lines {
            let rest = name
                .strip_prefix(module)
                .and_then(|rest| rest.strip_prefix('.'));
            let is_own = rest.is_some_and(|rest| !rest.contains('.'));
            if let Some(target) = line.target.as_ref().filter(|_| is_own) {
                *counts.entry(&target.module).or_default() += 1;
            }
        }
        counts
    }
}

fn is_wanted(module: &str, only: &BTreeSet<String>) -> bool {
    only.is_empty() || only.contains(module)
}

/// `{a b}` as `a` and `b`, and `X.{a b}` as `X.a` and `X.b`.
fn expanded(names: &str) -> Option<Vec<String>> {
    let Some((before, rest)) = names.split_once('{') else {
        return Some(vec![names.to_owned()]);
    };
    let inside = rest.strip_suffix('}')?;
    let names = inside.split_whitespace();
    Some(names.map(|name| format!("{before}{name}")).collect())
}

/// The new place of `old`, whose last part stands for `*`.
fn target(new: &str, old: &str) -> Option<Target> {
    let (module, names) = new.split_once('.')?;
    let last = old.rsplit('.').next()?;
    let names = names.replace('*', last);
    let (owner, name) = match names.split_once('.') {
        Some((owner, name)) => (Some(owner.to_owned()), name.to_owned()),
        None => (None, names),
    };
    Some(Target {
        module: module.to_owned(),
        owner,
        name,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{Table, Target};

    const TEXT: &str = "# a comment\n\
        std/clock.{Clock Time} -> std/time.*\n\
        std/clock.Clock.{nanos zone} !> std/time.Clock.*   # gives a Duration\n\
        std/net.Net.* !> std/net/tcp.serve   # a block\n\
        std/INT.max -> std/core.max\n\
        std/clock.gone -> -   # an `if` before it\n\
        label std/clock.at span: -> after:\n\
        std/moon.* -> std/time/moon.*\n\
        derived new: ToRow\n";

    fn target(module: &str, owner: Option<&str>, name: &str) -> Target {
        Target {
            module: module.to_owned(),
            owner: owner.map(str::to_owned),
            name: name.to_owned(),
        }
    }

    // [MOD-42]
    #[test]
    fn a_line_is_about_one_name_or_several() {
        let table = Table::parse(TEXT, &BTreeSet::new()).unwrap();
        let time = table.name("std/clock", "Time").unwrap();
        assert_eq!(time.target, Some(target("std/time", None, "Time")));
        assert_eq!(time.by_hand, None);
        let zone = table.member("std/clock", "Clock", "zone").unwrap();
        assert_eq!(zone.target, Some(target("std/time", Some("Clock"), "zone")));
        assert_eq!(zone.by_hand.as_deref(), Some("gives a Duration"));
        let listen = table.member("std/net", "Net", "listen").unwrap();
        assert_eq!(listen.target, Some(target("std/net/tcp", None, "serve")));
        let all = table.name("std/moon", "phase").unwrap();
        assert_eq!(all.target, Some(target("std/time/moon", None, "phase")));
        let max = table.name("std/u8", "max").unwrap();
        assert_eq!(max.target, Some(target("std/core", None, "max")));
        assert_eq!(table.name("std/clock", "gone").unwrap().target, None);
        assert_eq!(table.label_of("std/clock", "at", "span"), Some("after"));
        assert_eq!(table.most_of("std/clock"), Some("std/time"));
        assert_eq!(table.only_of("std/moon"), Some("std/time/moon"));
        assert_eq!(table.unknown, ["derived new: ToRow"]);
    }

    // [MOD-42]
    #[test]
    fn a_part_of_the_table_is_enough() {
        let only = BTreeSet::from(["std/net".to_owned()]);
        let table = Table::parse(TEXT, &only).unwrap();
        assert_eq!(table.name("std/clock", "Time"), None);
        assert!(table.member("std/net", "Net", "read").is_some());
        assert!(Table::parse("std/clock Time", &only).is_err());
    }
}
