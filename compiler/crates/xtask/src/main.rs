//! Repository checks and code generation. Run it with `cargo xtask <command>`.

mod clauses;
mod codegen;
mod coverage;
mod examples;
mod exceptions;
mod files;
mod layers;
mod layout;
mod library;
mod licenses;
mod messages;
mod random_programs;
mod ratchet;
#[cfg(feature = "rename")]
mod rename;
mod sizes;
mod spec;
mod syntax;

use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::process::ExitCode;
use std::result;

use files::Repository;

/// `xtask` only talks to developers, so any error text will do (STD-17).
type Result<T> = result::Result<T, Box<dyn Error>>;

const USAGE: &str = "\
Usage: cargo xtask <command>

  check          run all repository checks
  codegen        regenerate files that are derived from others
  ratchet        lower the numbers in ratchet.toml after an improvement
  spec-coverage  list the language rules without a test
  exceptions     list all suppressed lints with their reasons
  library        list what in the standard library breaks a principle, and with
                 --shorten take out of the list what is right by now
  licenses       print the licenses of everything that is inside a release
  parts          print the packages and libraries inside a release as CycloneDX
  rename         write programs anew after names of the library changed; it needs the compiler:
                 `cargo run -p xtask --features rename -- rename --help`
  clauses <folder>...
                 write the clauses of `handle` in programs of earlier versions anew
  random-programs --seed <n> --count <k> --out <folder>
                 write random test programs into a folder
";

fn main() -> Result<ExitCode> {
    let command = env::args().nth(1).unwrap_or_default();
    let repository = Repository::find()?;
    let mut out = io::stdout().lock();
    match command.as_str() {
        "check" => return check(&repository, &mut out),
        "codegen" => codegen::write(&repository)?,
        "ratchet" => ratchet::lower(&repository)?,
        "spec-coverage" => {
            for rule in coverage::untested(&repository)? {
                writeln!(out, "{}  {}", rule.id, rule.summary())?;
            }
        }
        "exceptions" => {
            for exception in exceptions::find(&repository)? {
                writeln!(out, "{exception}")?;
            }
        }
        "library" => {
            let arguments: Vec<String> = env::args().skip(2).collect();
            if !library::run(&repository, &arguments, &mut out)? {
                return Ok(ExitCode::FAILURE);
            }
        }
        "licenses" => licenses::write(&repository, &mut out)?,
        "parts" => licenses::write_parts(&repository, &mut out)?,
        #[cfg(feature = "rename")]
        "rename" => {
            let arguments: Vec<String> = env::args().skip(2).collect();
            rename::run(&arguments, &mut out)?;
        }
        "clauses" => {
            let arguments: Vec<String> = env::args().skip(2).collect();
            clauses::run(&repository, &arguments, &mut out)?;
        }
        "random-programs" => {
            let arguments: Vec<String> = env::args().skip(2).collect();
            random_programs::run(&repository, &arguments)?;
        }
        _ => {
            write!(io::stderr().lock(), "{USAGE}")?;
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn check(repository: &Repository, out: &mut impl Write) -> Result<ExitCode> {
    let problems = [
        codegen::check(repository)?,
        examples::check(repository)?,
        layers::check(repository)?,
        layout::check(repository)?,
        library::check(repository)?,
        library::check_sentences(repository)?,
        licenses::check(repository)?,
        messages::check(repository)?,
        sizes::check(repository)?,
        exceptions::check(repository)?,
        ratchet::check(repository)?,
    ]
    .concat();
    for problem in &problems {
        writeln!(out, "{problem}")?;
    }
    Ok(if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
