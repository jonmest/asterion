//! Counts the instructions of a program between marks that it writes (decision 0137).
//!
//! `asterion-steps <program> <arguments>` runs the program. A line that begins with `mark: ` on its standard error is a
//! mark: from there on, the processor stops after each instruction of the thread that wrote it, up to the next mark. For
//! each mark, the tool writes how many there were, and the text after `mark: `. So a count is the same on every machine
//! and however busy it is. After the mark `mark: -`, nothing is counted, and the program runs at full speed.
//!
//! Only for x86-64, whose instructions are the ones that are kept.

#[cfg(target_arch = "x86_64")]
mod traced;

use std::env;
use std::ffi::{OsStr, OsString};
use std::io;
use std::process::ExitCode;

/// Whether this was built with all optimizations. The runtime library is built by the same command, and takes more
/// instructions if somebody left out the slow ones to test sooner.
const IS_OPTIMIZED: bool = option_env!("CARGO_PROFILE_RELEASE_LTO").is_none();

fn main() -> ExitCode {
    let mut arguments = env::args_os().skip(1);
    let Some(program) = arguments.next() else {
        eprintln!("asterion-steps <program> <arguments>");
        return ExitCode::from(2);
    };
    if program == "--is-optimized" {
        println!("{IS_OPTIMIZED}");
        return ExitCode::SUCCESS;
    }
    match counted(&program, arguments) {
        Ok(()) => ExitCode::SUCCESS,
        Err(problem) => {
            eprintln!("asterion-steps: {problem}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(target_arch = "x86_64")]
fn counted(program: &OsStr, arguments: impl Iterator<Item = OsString>) -> io::Result<()> {
    for count in traced::run(program, arguments)? {
        println!("steps: {} {}", count.steps, count.mark);
    }
    Ok(())
}

#[cfg(not(target_arch = "x86_64"))]
fn counted(_: &OsStr, _: impl Iterator<Item = OsString>) -> io::Result<()> {
    Err(io::Error::other("only x86-64 is counted"))
}
