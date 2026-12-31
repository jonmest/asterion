//! The lines of the dependencies in `asterion.toml`, and what is wrong with what they allow (PKG-11).

use std::collections::BTreeSet;

use asterion_compile::{Audited, Used};
use asterion_spec::SpecRule;

use crate::audit::needs::{self, FOREIGN, Need, Way};
use crate::packages::manifest::{ALLOWS, At, Mistake, written};
use crate::packages::search::Found;
use crate::program::{self, Compiled};

/// A dependency that the program names in its `asterion.toml`.
pub(crate) struct Line {
    pub(crate) name: String,
    /// The place of its package in the list of all packages.
    pub(crate) package: usize,
    /// The system effects that it may use.
    pub(crate) allows: Vec<String>,
    /// The places of its package and of all packages that come with it.
    pub(crate) brings: BTreeSet<usize>,
    /// Whether it is for the tests of the program (PKG-18).
    pub(crate) for_tests: bool,
}

/// The dependencies of the first of these packages, which is the program.
pub(crate) fn lines(found: &[Found]) -> Vec<Line> {
    let Some(program) = found.first() else {
        return Vec::new();
    };
    let lines = program.dependencies.iter().map(|dependency| Line {
        name: dependency.name.clone(),
        package: dependency.package,
        allows: program
            .allowed
            .get(&dependency.name)
            .cloned()
            .unwrap_or_default(),
        brings: program::reachable(found, [dependency.package]),
        for_tests: dependency.used == Used::InTests,
    });
    lines.collect()
}

impl Line {
    /// Whether this line allows an effect.
    pub(crate) fn has(&self, effect: &str) -> bool {
        self.allows.iter().any(|allowed| allowed == effect)
    }

    /// Whether something public in the package, or in one that comes with it, has an effect.
    fn can_have(&self, effect: &str, compiled: &Compiled) -> bool {
        let packages = self.brings.iter();
        let names = packages.filter_map(|package| compiled.places.get(*package)?.name.as_ref());
        let mut audited = names.filter_map(|name| {
            let mut all = compiled.compilation.audit.iter();
            all.find(|audited| audited.name == *name)
        });
        audited.any(|audited| can_have(audited, effect))
            || compiled
                .needs
                .iter()
                .any(|need| need.effect == effect && need.lines.contains(&self.name))
    }
}

/// Whether something public in a package has an effect. Foreign code can also have a type without
/// any (FFI-03).
fn can_have(audited: &Audited, effect: &str) -> bool {
    audited.effects.iter().any(|used| used == effect)
        || (audited.has_foreign_code && effect == FOREIGN)
}

/// Whether one of the lines that a need is about allows it.
pub(crate) fn is_allowed(need: &Need, lines: &[Line]) -> bool {
    let mut allowing = lines.iter().filter(|line| line.has(&need.effect));
    allowing.any(|line| need.lines.contains(&line.name))
}

/// What is wrong with the lines of the dependencies in `asterion.toml`, whose text is `text`: a
/// dependency has an effect in the program that its line does not allow, or its line allows one that
/// it cannot have.
pub(crate) fn problems(compiled: &Compiled, text: &str) -> Vec<Mistake> {
    let mut problems = Vec::new();
    for line in &compiled.lines {
        let missing = compiled.needs.iter().filter(|need| {
            need.lines.first() == Some(&line.name) && !is_allowed(need, &compiled.lines)
        });
        let missing: Vec<_> = missing.collect();
        if !missing.is_empty() {
            problems.push(not_allowed(line, &missing, text));
        }
        let names = line.allows.iter();
        let too_much = names.filter(|name| !line.can_have(name, compiled));
        for name in too_much {
            problems.push(without_reason(line, name));
        }
    }
    problems
}

/// The error about a dependency that needs effects which its line does not allow, with the way to
/// each of them and the line that would allow them.
fn not_allowed(line: &Line, missing: &[&Need], text: &str) -> Mistake {
    let name = &line.name;
    let effects = missing.iter().map(|need| need.effect.as_str());
    let effects: BTreeSet<&str> = effects.collect();
    let effects: Vec<_> = effects.into_iter().collect();
    let places = needs::together(missing.iter().copied()).into_iter();
    let places = places.map(|place| {
        let Way { start, end, steps } = &place.first.way;
        let what = if place.first.is_foreign {
            "is foreign code, which can do anything, also what its type does not say".to_owned()
        } else {
            format!("has {}", joined(&place.effects))
        };
        format!("{end} {what}, and {start} calls it{steps}")
    });
    let mut notes: Vec<String> = places.collect();
    let more = effects.iter().map(ToString::to_string);
    let allows: Vec<_> = line.allows.iter().cloned().chain(more).collect();
    notes.push(format!(
        "if that is right, write {}",
        written::line_with(text, name, &allows)
    ));
    Mistake {
        rule: SpecRule::PKG_11,
        at: At::Dependency(name.clone()),
        message: format!(
            "`{name}` uses {}, which `allows` in `asterion.toml` does not list",
            joined(&effects)
        ),
        notes,
    }
}

/// The error about an effect that a line allows, and that nothing in the package has.
fn without_reason(line: &Line, effect: &str) -> Mistake {
    let name = &line.name;
    let section = if line.for_tests {
        "dev_dependencies"
    } else {
        "dependencies"
    };
    let keys = [section, name, ALLOWS, effect];
    Mistake {
        rule: SpecRule::PKG_11,
        at: At::Value(keys.map(str::to_owned).to_vec()),
        message: format!(
            "`allows` lists `{effect}` for `{name}`, but no public function of `{name}` uses it"
        ),
        notes: vec![
            "remove it, so that you are told if a later version starts to use it".to_owned(),
        ],
    }
}

/// The names as code, such as ``` `Clock`, `Files`, and `Http` ```.
pub(crate) fn joined(names: &[&str]) -> String {
    let names: Vec<_> = names.iter().map(|name| format!("`{name}`")).collect();
    match &names[..] {
        [] => String::new(),
        [one] => one.clone(),
        [one, other] => format!("{one} and {other}"),
        [others @ .., last] => format!("{}, and {last}", others.join(", ")),
    }
}
