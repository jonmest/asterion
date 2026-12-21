//! `--target`: what a program is compiled to.

use std::error::Error;
use std::fmt;

use asterion_codegen_native::Machine;
use clap::builder::{PossibleValuesParser, TypedValueParser};
use clap::{Arg, ArgMatches};

/// What a program is compiled to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    /// JavaScript, for Node and browsers.
    JavaScript,
    /// An executable for a machine (decision 0027).
    Native(Machine),
}

/// The names of the targets (ARC-18).
const TARGETS: [&str; 4] = [
    "javascript",
    "native",
    Machine::X64.name(),
    Machine::Arm64.name(),
];

/// Why `--target native` is refused: no native program runs on this machine.
#[derive(Debug)]
struct NoNativeTarget;

impl fmt::Display for NoNativeTarget {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "native programs run only on Linux, on x86-64 and arm64; name the machine to build \
             for, as in `--target {}`",
            Machine::X64.name()
        )
    }
}

impl Error for NoNativeTarget {}

/// The target with a name of `TARGETS`.
fn named_target(name: &str) -> Result<Target, NoNativeTarget> {
    if name == "native" {
        return Machine::here().map(Target::Native).ok_or(NoNativeTarget);
    }
    let machine = Machine::ALL
        .into_iter()
        .find(|machine| machine.name() == name);
    Ok(machine.map_or(Target::JavaScript, Target::Native))
}

/// The argument `--target`.
pub(crate) fn argument() -> Arg {
    Arg::new("target")
        .long("target")
        .value_parser(PossibleValuesParser::new(TARGETS).try_map(|name| named_target(&name)))
        .default_value("javascript")
        .help("What the program is compiled to: JavaScript, or an executable for this machine (`native`) or the one that is named")
}

/// The target that the arguments choose.
pub(crate) fn chosen(arguments: &ArgMatches) -> Target {
    let target = arguments.get_one::<Target>("target").copied();
    target.unwrap_or(Target::JavaScript)
}
