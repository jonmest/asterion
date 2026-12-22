//! `asterion audit`, and the check that a program trusts the foreign code of its dependencies.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::{Audited, Compilation, Entry, Library, Program, Reach, ReachedFrom};
use asterion_span::ItemId;
use clap::ArgMatches;

use crate::packages;
use crate::packages::lock::Mode;
use crate::program::{self, Compiled, Files, Place};
use crate::text;

/// What the program reaches of the foreign code of its dependencies (PKG-11).
pub(crate) enum Reached {
    /// It has nothing to start from, so all foreign code counts.
    Everything,
    /// The dependencies with foreign code that it reaches, in the order of the packages.
    Some(Vec<Used>),
}

/// A dependency whose foreign code the program reaches.
#[derive(Clone)]
pub(crate) struct Used {
    pub(crate) package: String,
    /// The shortest way to it, such as ``` `main` reaches `ui.draw` through `ui.show` ```.
    pub(crate) way: String,
}

/// Where a reach started.
#[derive(Clone, Copy)]
enum Start {
    /// `main` (PKG-11).
    Main,
    /// Every public function of a package without `main` (PKG-12).
    Public,
    /// The tests of a package (PKG-12).
    Tests,
}

/// What `asterion audit` follows of the program, from `main` or every public function, and from
/// its tests when asked (PKG-12).
struct Reaching {
    start: Start,
    used: Vec<Used>,
    tests_used: Vec<Used>,
}

impl Reaching {
    /// Follows `program` for `files`, from `main` or every public function, and from the tests
    /// when `files` has them.
    fn of(compiled: &Compiled, program: &Program, files: Files) -> Self {
        let follow = Follow {
            compilation: &compiled.compilation,
            program,
            places: &compiled.places,
        };
        let (start, reach) = match &program.main {
            Some(_) => (Start::Main, program.reach(Entry::Main)),
            None => (
                Start::Public,
                program.reach_from(&compiled.compilation.public_functions),
            ),
        };
        let used = follow.used(&reach, start, None);
        let tests_used = match files {
            Files::WithTests | Files::Everything => {
                let tests = program.reach(Entry::Tests);
                follow.used(&tests, Start::Tests, Some(&reach))
            }
            Files::Program => Vec::new(),
        };
        Self {
            start,
            used,
            tests_used,
        }
    }

    /// What the program reaches from both its normal start and its tests.
    fn everything(&self) -> Reached {
        let mut all = self.used.clone();
        for one in &self.tests_used {
            if !all.iter().any(|known| known.package == one.package) {
                all.push(one.clone());
            }
        }
        Reached::Some(all)
    }
}

/// Which files `asterion audit` reads for its arguments (PKG-12).
pub(crate) fn files(arguments: &ArgMatches) -> Files {
    if arguments.get_flag("tests") {
        Files::WithTests
    } else {
        Files::Program
    }
}

/// Lists each dependency of the program at `path` with the system effects that its public
/// functions use, and whether it contains `extern` declarations, and whether `main` reaches one
/// (PKG-12). With `files` that have tests, it also follows the tests of the package. For a
/// package without `main`, it follows from every public function.
pub(crate) fn run(
    path: &Path,
    files: Files,
    library: &Library,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let request = program::Request {
        mode: Mode::Keep,
        files,
        trust: program::Trust::Skipped,
        target: None,
        code: program::Code::Plain,
        library,
    };
    let target = program::Target::Program(path);
    let Some(compiled) = program::compile_files(&target, &request, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(program) = &compiled.compilation.program else {
        return Ok(ExitCode::FAILURE);
    };
    if program.main.is_some() {
        writeln!(out, "{}", text::uses(&compiled.compilation))?;
    }
    if compiled.compilation.audit.is_empty() {
        writeln!(out, "the program has no dependencies")?;
    }
    let reach = Reaching::of(&compiled, program, files);
    show_packages(&compiled, &reach, out)?;
    let reached = reach.everything();
    let problems = problems_for(&compiled, &reached, Files::Program);
    report(path, problems, err)
}

/// Writes the line of each dependency, and where the code reaches its foreign code.
fn show_packages(compiled: &Compiled, reach: &Reaching, out: &mut impl Write) -> io::Result<()> {
    let audit = &compiled.compilation.audit;
    let width = audit.iter().map(|package| package.name.len()).max();
    let width = width.unwrap_or_default();
    for package in audit {
        let line = package_line(package, compiled);
        writeln!(out, "{:width$}  {line}", package.name)?;
        if package.has_foreign_code {
            show_reach(package, reach, width, out)?;
        }
    }
    Ok(())
}

/// What one dependency uses and has, as part of the line that names it.
fn package_line(package: &Audited, compiled: &Compiled) -> String {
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
    format!("{effects}{foreign}{untrusted}{for_tests}")
}

/// Writes where the code reaches one dependency with foreign code, and what only the tests reach.
fn show_reach(
    package: &Audited,
    reach: &Reaching,
    width: usize,
    out: &mut impl Write,
) -> io::Result<()> {
    let reached = reach.used.iter().find(|used| used.package == package.name);
    if matches!(reach.start, Start::Public) {
        let way = reached.map_or("from every public function: none reaches them", |used| {
            &used.way
        });
        writeln!(out, "{:width$}  {way}", "")?;
    } else {
        let way = reached.map_or("`main` reaches none of them", |used| &used.way);
        writeln!(out, "{:width$}  {way}", "")?;
    }
    let tests = reach
        .tests_used
        .iter()
        .find(|used| used.package == package.name);
    if let Some(used) = tests {
        writeln!(out, "{:width$}  only tests reach:", "")?;
        writeln!(out, "{:width$}    {}", "", used.way)?;
    }
    Ok(())
}

/// Writes the problems with `[trust]`, and ends with a failure when there are some.
fn report(path: &Path, problems: Vec<String>, err: &mut impl Write) -> io::Result<ExitCode> {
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
    let (start, reach) = match files {
        Files::Program | Files::Everything if program.main.is_some() => {
            (Start::Main, program.reach(Entry::Main))
        }
        Files::WithTests if !program.tests.is_empty() => {
            (Start::Tests, program.reach(Entry::Tests))
        }
        Files::Program | Files::WithTests | Files::Everything => return Reached::Everything,
    };
    let follow = Follow {
        compilation,
        program,
        places,
    };
    let mut used = follow.used(&reach, start, None);
    if files == Files::Everything {
        let tests = follow.used(&program.reach(Entry::Tests), Start::Tests, Some(&reach));
        used.extend(tests);
    }
    Reached::Some(used)
}

/// How `asterion audit` follows the code of a program to the foreign code of its dependencies.
struct Follow<'program> {
    compilation: &'program Compilation,
    program: &'program Program,
    places: &'program [Place],
}

impl Follow<'_> {
    /// The dependencies with foreign code that `reach` reaches, and the shortest way to one of
    /// them, skipping what `skip` already reached. `start` says how to write the way.
    fn used(&self, reach: &Reach, start: Start, skip: Option<&Reach>) -> Vec<Used> {
        let names = Names {
            compilation: self.compilation,
            program: self.program,
        };
        let mut used: Vec<Used> = Vec::new();
        // The program itself is the first package.
        let dependencies = self
            .program
            .foreign
            .iter()
            .filter(|foreign| foreign.package > 0);
        let reached = dependencies.filter(|foreign| {
            reach.contains(foreign.id) && skip.is_none_or(|skip| !skip.contains(foreign.id))
        });
        for foreign in reached {
            let place = self.places.get(foreign.package);
            let Some(package) = place.and_then(|place| place.name.clone()) else {
                continue;
            };
            if used.iter().any(|used| used.package == package) {
                continue;
            }
            let mut way = names.way(&reach.way_to(foreign.id));
            if matches!(start, Start::Public) {
                way = format!("from every public function: {way}");
            }
            used.push(Used { package, way });
        }
        used
    }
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
    problems_for(compiled, &compiled.reached, files)
}

/// The same as [`problems`], with a reach that is not the one that `compiled` computed.
fn problems_for(compiled: &Compiled, reached: &Reached, files: Files) -> Vec<String> {
    let (audit, trusted) = (&compiled.compilation.audit, &compiled.trusted);
    let foreign = audit.iter().filter(|package| package.has_foreign_code);
    let names: Vec<_> = foreign.clone().map(|package| &package.name).collect();
    let only_for_tests = &compiled.only_for_tests;
    let missing = match reached {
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
        Files::WithTests | Files::Everything => true,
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
