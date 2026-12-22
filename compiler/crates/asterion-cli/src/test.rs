//! `asterion test`: which tests it runs, and running them for the browser.

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_compile::{Library, PackageTarget, Program};
use clap::{Arg, ArgMatches, Command, value_parser};

use crate::build::foreign::{self, Wanted};
use crate::changes;
use crate::program;
use crate::run::{self, Replace};
use crate::text;

/// Which tests run, and how.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Chosen<'arguments> {
    /// The text that the module and the name of a test have to contain (MOD-22).
    only: Option<&'arguments str>,
    /// The seed of the inputs that tests make up, if it is not the usual one (MOD-25).
    seed: Option<u64>,
    /// The seconds that a test may take, if it is not the usual limit (MOD-22).
    time_limit: Option<u64>,
    pub(crate) replace: Replace,
}

impl<'arguments> Chosen<'arguments> {
    pub(crate) fn new(arguments: &'arguments ArgMatches, replace: Replace) -> Self {
        Self {
            only: arguments.get_one::<String>("only").map(String::as_str),
            seed: arguments.get_one::<u64>("seed").copied(),
            time_limit: arguments.get_one::<u64>("time-limit").copied(),
            replace,
        }
    }

    /// Every test.
    pub(crate) fn all(replace: Replace) -> Self {
        Self {
            only: None,
            seed: None,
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

    /// The program with only the chosen tests and what they need. Says so if there is none, as a
    /// mistyped text would otherwise look like tests that pass.
    pub(crate) fn tests_of(self, program: Program, err: &mut impl Write) -> io::Result<Program> {
        let Some(only) = self.only else {
            return Ok(program.for_tests());
        };
        let mut program = program;
        program
            .tests
            .retain(|test| format!("{}: {}", test.module, test.name).contains(only));
        if program.tests.is_empty() {
            writeln!(err, "no test has `{only}` in its module and name")?;
        }
        Ok(program.for_tests())
    }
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
            "Gives the tests that make up their inputs other ones than the usual, from this number",
        );
    let time_limit = Arg::new("time-limit")
        .long("time-limit")
        .value_name("seconds")
        .value_parser(value_parser!(u64).range(1..=86_400))
        .help("Stops a test after this time, and not after 60 seconds");
    command.arg(seed).arg(time_limit).arg(
        Arg::new("only").long("only").value_name("text").help(
            "Runs only the tests with this text in `<module>: <name>`, as the results show them",
        ),
    )
}

/// Runs the chosen tests of the program at `path`. They print their results themselves.
pub(crate) fn run(
    path: &Path,
    library: &Library,
    chosen: Chosen<'_>,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let compiled = program::compile_tests(path, PackageTarget::Browser, library, err)?;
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
        return Ok(ExitCode::FAILURE);
    };
    let program = chosen.tests_of(program, err)?;
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !foreign::has_foreign_files(functions, &places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    let code = asterion_js::tests(&program, &foreign::addresses(&places)?);
    run::run_with_node(&code, &[], &chosen.variables(), chosen.replace, err)
}
