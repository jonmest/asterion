//! `asterion test`: which tests it runs, and running them for the browser.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::{PackageTarget, Program};
use asterion_core::{FoundBy, Test};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use crate::build::foreign::{self, Wanted};
use crate::changes;
use crate::program::{self, Code, Session};
use crate::run::{self, Replace};
use crate::text;
use crate::tools::watch;

/// Which tests run, and how.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chosen<'arguments> {
    /// The text that the module and the name of a test have to contain (MOD-22).
    only: Option<&'arguments str>,
    /// The file whose tests run, if it is only one of its package (PKG-32).
    file: Option<&'arguments OneFile>,
    /// The number that cases by chance follow from, if it is not the usual one (MOD-25).
    seed: Option<u64>,
    /// Whether to show which lines the tests reach (CMD-03).
    pub(crate) has_coverage: bool,
    /// The seconds that a test may take, if it is not the usual limit (MOD-22).
    time_limit: Option<u64>,
    pub(crate) replace: Replace,
}

/// A file of a package whose tests are asked for.
#[derive(PartialEq, Eq)]
pub(crate) struct OneFile {
    pub(crate) path: PathBuf,
    /// The path of its module.
    pub(crate) module: String,
}

impl<'arguments> Chosen<'arguments> {
    pub(crate) fn new(
        arguments: &'arguments ArgMatches,
        file: Option<&'arguments OneFile>,
        replace: Replace,
    ) -> Self {
        let has_coverage = arguments.get_flag("coverage");
        Self {
            only: arguments.get_one::<String>("only").map(String::as_str),
            file,
            seed: arguments.get_one::<u64>("seed").copied(),
            time_limit: arguments.get_one::<u64>("time-limit").copied(),
            has_coverage,
            // The coverage is shown after the tests.
            replace: if has_coverage { Replace::No } else { replace },
        }
    }

    /// The tests with this text in their module and name.
    pub(crate) fn only(text: &'arguments str) -> Self {
        Self {
            only: Some(text),
            ..Self::all(Replace::No)
        }
    }

    /// Every test.
    pub(crate) fn all(replace: Replace) -> Self {
        Self {
            only: None,
            file: None,
            seed: None,
            has_coverage: false,
            time_limit: None,
            replace,
        }
    }

    /// The environment variables for the program that runs the tests: whether results have colors,
    /// the seed, and the time limit.
    pub(crate) fn variables(self) -> Vec<Variable> {
        let colors = text::color_variable().map(|name| Variable {
            name,
            value: "1".to_owned(),
        });
        let seed = self.seed.map(|seed| Variable {
            name: "ASTERION_TEST_SEED",
            value: seed.to_string(),
        });
        let time_limit = self.time_limit.map(|seconds| Variable {
            name: "ASTERION_TEST_LIMIT",
            value: seconds.to_string(),
        });
        colors.into_iter().chain(seed).chain(time_limit).collect()
    }

    /// Whether the program has a test that was asked for. If only some are asked for and there is
    /// none, the command fails, as a mistyped text would otherwise look like tests that pass.
    pub(crate) fn has_any(self, program: &Program) -> bool {
        let is_for_all = self.only.is_none() && self.file.is_none();
        is_for_all || program.tests.iter().any(|test| self.is_asked_for(test))
    }

    fn is_asked_for(self, test: &Test) -> bool {
        let is_in_file = self.file.is_none_or(|file| file.module == test.module);
        let name = format!("{}: {}", test.module, test.name);
        is_in_file && self.only.is_none_or(|only| name.contains(only))
    }

    /// Says that no test is one that was asked for.
    pub(crate) fn say_none(self, err: &mut impl Write) -> io::Result<()> {
        let of_file = self.file.map(|file| format!(" of {}", file.path.display()));
        let of_file = of_file.unwrap_or_default();
        match (self.only, self.file) {
            (None, Some(file)) => writeln!(err, "there are no tests in {}", file.path.display()),
            (only, _) => writeln!(
                err,
                "no test{of_file} has `{}` in its name or in the name of its module",
                only.unwrap_or_default()
            ),
        }
    }

    /// The program with only the chosen tests and what they need. `also` stands for what the tests
    /// use besides the code.
    pub(crate) fn tests_of(
        self,
        mut program: Program,
        also: u64,
        err: &mut impl Write,
    ) -> io::Result<Program> {
        program.tests.retain(|test| self.is_asked_for(test));
        let mut program = program.for_tests();
        // What the tests reach is what all of them reach together.
        if !self.has_coverage {
            watch::not_passed(&mut program, also, err)?;
        }
        Ok(program.for_tests())
    }
}

/// Whether `asterion test --watch` has nothing to run after a change, because no test can have
/// another result.
pub(crate) fn is_done(program: &Program) -> bool {
    program.tests.is_empty() && watch::is_watching()
}

/// An environment variable.
pub(crate) struct Variable {
    pub(crate) name: &'static str,
    pub(crate) value: String,
}

/// Adds the arguments that only `asterion test` has.
pub(crate) fn with_arguments(command: Command) -> Command {
    let seed = Arg::new("seed")
        .long("seed")
        .value_name("number")
        .value_parser(value_parser!(u64))
        .help(
            "A number that chooses the cases of `random_cases`: the same number gives the same \
             cases",
        );
    let coverage = Arg::new("coverage")
        .long("coverage")
        .action(ArgAction::SetTrue)
        .help("Shows which lines the tests run, and writes them into `dist/lcov.info` as well");
    let time_limit = Arg::new("time-limit")
        .long("time-limit")
        .value_name("seconds")
        .value_parser(value_parser!(u64).range(1..=86_400))
        .help("Stops a test after this time; otherwise after 60 seconds");
    command.arg(seed).arg(coverage).arg(time_limit).arg(
        Arg::new("only").long("only").value_name("text").help(
            "Runs only the tests with this text in `<module>: <name>`, as the results show them",
        ),
    )
}

/// Runs the chosen tests of the program at `path`. They print their results themselves. `None` if no
/// test is one that was asked for.
pub(crate) fn run(
    path: &Path,
    library: &Session,
    chosen: Chosen<'_>,
    err: &mut impl Write,
) -> io::Result<Option<ExitCode>> {
    if chosen.has_coverage {
        writeln!(
            err,
            "`--coverage` works only for native programs, and these tests run as JavaScript"
        )?;
    }
    let (target, code) = (PackageTarget::Browser, Code::Plain);
    let compiled = program::compile_tests(path, target, code, library, err)?;
    if let Some(compiled) = compiled
        .as_ref()
        .filter(|compiled| compiled.compilation.program.is_some())
    {
        changes::api::warn(path, &compiled.compilation.apis, err)?;
        changes::proto::warn(path, err)?;
    }
    let Some((Some(program), places)) =
        compiled.map(|compiled| (compiled.compilation.program, compiled.places))
    else {
        return Ok(Some(ExitCode::FAILURE));
    };
    if !chosen.has_any(&program) {
        return Ok(None);
    }
    let also = if watch::is_watching() {
        foreign::hash(&places)
    } else {
        0
    };
    let program = program.with_keys_found_by(FoundBy::Order);
    let program = chosen.tests_of(program, also, err)?;
    if is_done(&program) {
        return Ok(Some(ExitCode::SUCCESS));
    }
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !foreign::has_foreign_files(functions, &places, err)? {
        return Ok(Some(ExitCode::FAILURE));
    }
    let code = asterion_js::tests(&program, &foreign::addresses(&places)?);
    run::run_with_node(&code, &[], &chosen.variables(), chosen.replace, err).map(Some)
}
