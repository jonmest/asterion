//! `asterion audit`, and the check that a program trusts the foreign code of its dependencies.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::{Audited, Compilation, Entry, Library, Program, ReachedFrom};
use asterion_span::ItemId;

use crate::packages;
use crate::program::{self, Compiled, Files, Place};

/// What the program reaches of the foreign code of its dependencies (PKG-11).
pub(crate) enum Reached {
    /// It has nothing to start from, so all foreign code counts.
    Everything,
    /// The dependencies with foreign code that it reaches, in the order of the packages.
    Some(Vec<Used>),
}

/// A dependency whose foreign code the program reaches.
pub(crate) struct Used {
    pub(crate) package: String,
    /// The shortest way to it, such as ``` `main` reaches `ui.draw` through `ui.show` ```.
    pub(crate) way: String,
}

/// Lists each dependency of the program at `path` with the system effects that its public
/// functions use, and whether it contains `extern` declarations, and whether `main` reaches one
/// (PKG-12).
pub(crate) fn run(
    path: &Path,
    library: &Library,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(compiled) = program::compile_for_audit(path, library, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    if compiled.compilation.program.is_none() {
        return Ok(ExitCode::FAILURE);
    }
    let audit = &compiled.compilation.audit;
    if audit.is_empty() {
        writeln!(out, "the program has no dependencies")?;
    }
    let width = audit.iter().map(|package| package.name.len()).max();
    let width = width.unwrap_or_default();
    for package in audit {
        let effects = if package.effects.is_empty() {
            "uses no system effects".to_owned()
        } else {
            format!("uses {}", package.effects.join(", "))
        };
        let trusted = compiled.trusted.contains(&package.name);
        let foreign = if package.has_foreign_code {
            ", and has `extern` declarations"
        } else {
            ""
        };
        let untrusted = if package.has_foreign_code && !trusted {
            ", and is not trusted"
        } else {
            ""
        };
        let for_tests = if compiled.only_for_tests.contains(&package.name) {
            ", and is used only by tests"
        } else {
            ""
        };
        let line = format!(
            "{:width$}  {effects}{foreign}{untrusted}{for_tests}",
            package.name
        );
        writeln!(out, "{line}")?;
        if let (true, Reached::Some(used)) = (package.has_foreign_code, &compiled.reached) {
            let used = used.iter().find(|used| used.package == package.name);
            let way = used.map_or("`main` reaches none of them", |used| &used.way);
            writeln!(out, "{:width$}  {way}", "")?;
        }
    }
    let problems = problems(&compiled, Files::Program);
    if problems.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let file = path.join(packages::manifest::FILE);
    for problem in problems {
        writeln!(err, "{}: {problem}", file.display())?;
    }
    Ok(ExitCode::FAILURE)
}

/// What the program that `files` make of `compilation` reaches of the foreign code of its
/// dependencies: from `main` in a build, and from the tests in a test build (PKG-11).
pub(crate) fn reached(compilation: &Compilation, places: &[Place], files: Files) -> Reached {
    let Some(program) = &compilation.program else {
        return Reached::Everything;
    };
    let entry = match files {
        Files::Program if program.main.is_some() => Entry::Main,
        Files::WithTests if !program.tests.is_empty() => Entry::Tests,
        Files::Program | Files::WithTests => return Reached::Everything,
    };
    let reach = program.reach(entry);
    let names = Names {
        compilation,
        program,
    };
    let mut used: Vec<Used> = Vec::new();
    // The program itself is the first package.
    let dependencies = program.foreign.iter().filter(|foreign| foreign.package > 0);
    let reached = dependencies.filter(|foreign| reach.contains(foreign.id));
    for foreign in reached {
        let place = places.get(foreign.package);
        let Some(package) = place.and_then(|place| place.name.clone()) else {
            continue;
        };
        if used.iter().any(|used| used.package == package) {
            continue;
        }
        let way = names.way(&reach.way_to(foreign.id));
        used.push(Used { package, way });
    }
    Reached::Some(used)
}

/// The names of the steps on a way through a program.
struct Names<'program> {
    compilation: &'program Compilation,
    program: &'program Program,
}

impl Names<'_> {
    /// The way as words: where it starts, where it ends, and the steps between.
    fn way(&self, way: &[ReachedFrom]) -> String {
        let names: Vec<String> = way.iter().map(|step| self.step(*step)).collect();
        let Some((start, rest)) = names.split_first() else {
            return String::new();
        };
        let Some((end, between)) = rest.split_last() else {
            return format!("{start} reaches itself");
        };
        if between.is_empty() {
            return format!("{start} reaches {end}");
        }
        format!("{start} reaches {end} through {}", between.join(", then "))
    }

    fn step(&self, step: ReachedFrom) -> String {
        match step {
            ReachedFrom::Test(index) => self.program.tests.get(index).map_or_else(
                || "a test".to_owned(),
                |test| format!("the test \"{}\" in `{}`", test.name, test.module),
            ),
            ReachedFrom::Item(item) => self.item(item),
        }
    }

    fn item(&self, item: ItemId) -> String {
        if self.program.main.as_ref().map(|main| main.function) == Some(item) {
            return "`main`".to_owned();
        }
        let module = self.compilation.module_of(item.file).unwrap_or_default();
        let mut implementations = self.program.implementations.iter();
        if let Some(implementation) = implementations.find(|found| found.id == item) {
            return format!("`impl {}` in `{module}`", implementation.name);
        }
        let mut functions = self.program.functions.iter();
        let function = functions.find(|function| function.id == item);
        let mut foreign = self.program.foreign.iter();
        let name = function.map(|function| &function.name).or_else(|| {
            foreign
                .find(|foreign| foreign.id == item)
                .map(|foreign| &foreign.name)
        });
        let name = name.map_or("", String::as_str);
        // A function of an implementation is called after it, as in `impl Show for Order.show`.
        if name.starts_with("impl ") {
            return format!("`{name}` in `{module}`");
        }
        format!("`{module}.{name}`")
    }
}

/// What is wrong with the list of trusted packages: a dependency whose foreign code the program
/// reaches that is not in it, or a name in it that is no dependency with `extern` declarations
/// (PKG-11).
pub(crate) fn problems(compiled: &Compiled, files: Files) -> Vec<String> {
    let (audit, trusted) = (&compiled.compilation.audit, &compiled.trusted);
    let foreign = audit.iter().filter(|package| package.has_foreign_code);
    let names: Vec<_> = foreign.clone().map(|package| &package.name).collect();
    let only_for_tests = &compiled.only_for_tests;
    let missing = match &compiled.reached {
        Reached::Everything => everything_missing(audit, trusted, only_for_tests, files),
        Reached::Some(used) => used
            .iter()
            .filter(|used| !trusted.contains(&used.package))
            .map(|used| {
                format!(
                    "the dependency `{}` has `extern` declarations that the program uses, which \
                     can do what no effect shows: {}. To allow that, add it to `foreign` under \
                     `[trust]`",
                    used.package, used.way
                )
            })
            .collect(),
    };
    let wrong = trusted.iter().filter(|name| !names.contains(name));
    let wrong = wrong.map(|name| {
        format!(
            "`[trust]` lists `{name}`, which is not a dependency with `extern` declarations. \
             Remove it, so that it is not trusted by mistake later"
        )
    });
    missing.into_iter().chain(wrong).collect()
}

/// The dependencies with `extern` declarations that are not trusted, for a program that has
/// nothing to start from.
fn everything_missing(
    audit: &[Audited],
    trusted: &[String],
    only_for_tests: &[String],
    files: Files,
) -> Vec<String> {
    let foreign = audit.iter().filter(|package| package.has_foreign_code);
    let missing = foreign.filter(|package| !trusted.contains(&package.name));
    let missing = missing.filter(|package| match files {
        Files::Program => !only_for_tests.contains(&package.name),
        Files::WithTests => true,
    });
    let missing = missing.map(|package| {
        let name = &package.name;
        let modules = package.foreign_modules.iter();
        let modules: Vec<_> = modules.map(|module| format!("`{module}`")).collect();
        format!(
            "the dependency `{name}` has `extern` declarations (in {}), which can do what no \
             effect shows. To allow that, add it to `foreign` under `[trust]`",
            modules.join(", ")
        )
    });
    missing.collect()
}
