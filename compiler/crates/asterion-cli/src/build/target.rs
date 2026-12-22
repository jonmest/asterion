//! `--target`: what a program is compiled to.

use std::error::Error;
use std::fmt;
use std::io::{self, Write};
use std::path::Path;

use asterion_codegen_native::Machine;
use asterion_compile::PackageTarget;
use clap::builder::{PossibleValue, PossibleValuesParser, TypedValueParser};
use clap::{Arg, ArgMatches};

use crate::packages::search::targets::{self, Purpose};

/// What a program is compiled to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// JavaScript, for browsers. The tests of a page run with Node.
    Browser,
    /// An executable for a machine (decision 0027).
    Native(Machine),
}

/// The name that `browser` had before.
const OLD_NAME: &str = "javascript";

/// Why a native program is refused: none runs on this machine.
#[derive(Debug)]
pub(crate) struct NoNativeTarget;

impl fmt::Display for NoNativeTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x64, arm64] = [Machine::X64.name(), Machine::Arm64.name()];
        write!(
            formatter,
            "native programs run only on Linux, on x86-64 and arm64. `asterion build --target \
             {x64}` or `--target {arm64}` writes one here for such a machine, for example for a \
             container. Code that works everywhere can be tried here with `--target browser`, \
             which needs Node"
        )
    }
}

impl Error for NoNativeTarget {}

impl Target {
    /// The target of a package that it is one of (PKG-03).
    fn of_package(self) -> PackageTarget {
        match self {
            Self::Browser => PackageTarget::Browser,
            Self::Native(_) => PackageTarget::Native,
        }
    }
}

/// The native target of the machine that this runs on.
pub(crate) fn native_here() -> Result<Target, NoNativeTarget> {
    Machine::here().map(Target::Native).ok_or(NoNativeTarget)
}

/// The target with a name of `argument`.
fn named_target(name: &str) -> Result<Target, NoNativeTarget> {
    let machine = Machine::ALL
        .into_iter()
        .find(|machine| machine.name() == name);
    match machine {
        Some(machine) => Ok(Target::Native(machine)),
        None if name == PackageTarget::Native.name() => native_here(),
        None => Ok(Target::Browser),
    }
}

/// The argument `--target`.
pub(crate) fn argument() -> Arg {
    let names = [
        PossibleValue::new(PackageTarget::Native.name()),
        PossibleValue::new(PackageTarget::Browser.name()).alias(OLD_NAME),
        PossibleValue::new(Machine::X64.name()),
        PossibleValue::new(Machine::Arm64.name()),
    ];
    Arg::new("target")
        .long("target")
        .value_parser(PossibleValuesParser::new(names).try_map(|name| named_target(&name)))
        .help(
            "What the program is compiled to: an executable for this machine (`native`) or the \
             one that is named, or JavaScript (`browser`); otherwise what `targets` in its \
             `asterion.toml` says, and `native` without it",
        )
}

/// The target that the arguments name, if they name one.
pub(crate) fn asked(arguments: &ArgMatches) -> Option<Target> {
    arguments.get_one::<Target>("target").copied()
}

/// The target for the package at `path`: the one that was `asked` for, or the one that the
/// package is for (PKG-03). `None` after the problem was shown.
pub(crate) fn chosen(
    path: &Path,
    asked: Option<Target>,
    purpose: Purpose,
    err: &mut impl Write,
) -> io::Result<Option<Target>> {
    let of_package = match targets::chosen(path, asked.map(Target::of_package), purpose) {
        Ok(target) => target,
        Err(problem) => {
            writeln!(err, "{problem}")?;
            return Ok(None);
        }
    };
    let usual = match of_package {
        PackageTarget::Browser => Ok(Target::Browser),
        PackageTarget::Native => native_here(),
    };
    match asked.map_or(usual, Ok) {
        Ok(target) => Ok(Some(target)),
        Err(problem) => {
            writeln!(err, "{}: {problem}", path.display())?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NoNativeTarget;

    // [PKG-03]
    #[test]
    fn a_machine_without_native_programs_is_told_what_to_do() {
        let message = NoNativeTarget.to_string();
        for way in ["asterion build --target linux-x64", "--target browser"] {
            assert!(message.contains(way), "{message}");
        }
    }
}
