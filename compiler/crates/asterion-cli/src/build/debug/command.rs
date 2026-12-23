//! Builds a program for a debugger, and becomes the debugger. The scripts that come with `asterion`
//! show the values and the tasks in it.

use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, Command, ExitCode};

use asterion_lsp::debugging;
use clap::{Arg, ArgAction, ArgMatches, Command as Clap};

use crate::build::native;
use crate::build::target::{self, Target};
use crate::command_line;
use crate::disk;
use crate::packages::search::targets::Purpose;

use super::installed::{Debugger, find};

/// The name of the command.
pub(crate) const COMMAND: &str = "debug";

/// The files for a debugger: the values for both, one script for each, and what stands for the code
/// of the libraries (`asterion-codegen-native/src/debug/lines.rs`).
const FILES: [(&str, &str); 4] = [
    ("asterion_values.py", include_str!("asterion_values.py")),
    (FOR_GDB, include_str!("asterion_gdb.py")),
    (FOR_LLDB, include_str!("asterion_lldb.py")),
    (
        "the libraries",
        "code of a library, whose lines are not here\n",
    ),
];
const FOR_GDB: &str = "asterion_gdb.py";
const FOR_LLDB: &str = "asterion_lldb.py";

/// What a shell does: it runs the debugger, and removes its folder when it ends, however that is.
/// Ctrl-C is for the debugger, and the shell goes on waiting.
const SHELL: &str = r#"trap : INT; "$@"; code=$?; rm -rf "$0"; exit $code"#;

/// The command line of `asterion debug`.
pub(crate) fn command(path: Arg) -> Clap {
    Clap::new(COMMAND)
        .about("Runs a native program in the debugger that is installed: gdb or lldb")
        .arg(path)
        .arg(
            Arg::new("test")
                .long("test")
                .value_name("text")
                .help("Runs the first test with this text in `<module>: <name>`, and not `main`"),
        )
        .arg(
            Arg::new("dap").long("dap").action(ArgAction::SetTrue).help(
                "Speaks with an editor over the Debug Adapter Protocol, for which gdb is needed",
            ),
        )
        .arg(command_line::passed_arguments())
}

/// The program that the arguments name. A test can be in any file of a package, and `main` only in one.
pub(crate) fn path(arguments: &ArgMatches) -> io::Result<PathBuf> {
    if arguments.contains_id("test") {
        command_line::package_path(arguments)
    } else {
        command_line::program_path(arguments)
    }
}

/// Runs `asterion debug`.
pub(crate) fn run(
    path: &Path,
    arguments: &ArgMatches,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let wanted = Wanted {
        path,
        test: arguments.get_one::<String>("test").map(String::as_str),
        arguments: command_line::passed(arguments),
    };
    if !arguments.get_flag("dap") {
        if let Some(mut session) = session(&wanted, Speaks::Terminal, err)? {
            return Err(session.exec());
        }
        return Ok(ExitCode::FAILURE);
    }
    // An editor shows no text of a program that ends, but the answer to its first question.
    let mut problems = Vec::new();
    if let Some(mut session) = session(&wanted, Speaks::Editor, &mut problems)? {
        return Err(session.exec());
    }
    let problems = String::from_utf8_lossy(&problems);
    debugging::refuse(io::stdin().lock(), &mut io::stdout().lock(), &problems)?;
    Ok(ExitCode::FAILURE)
}

/// What is debugged.
struct Wanted<'arguments> {
    /// Where the program is.
    path: &'arguments Path,
    /// The text of a test, to run that and not `main`.
    test: Option<&'arguments str>,
    /// What the program gets.
    arguments: Vec<String>,
}

/// Who uses the debugger.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Speaks {
    Terminal,
    Editor,
}

/// The debugger with a program, ready to start, or `None` after the problems were
/// shown.
fn session(
    wanted: &Wanted<'_>,
    speaks: Speaks,
    err: &mut impl Write,
) -> io::Result<Option<Command>> {
    let purpose = wanted.test.map_or(Purpose::Program, |_| Purpose::Tests);
    let machine = match target::chosen(wanted.path, None, purpose, err)? {
        Some(Target::Native(machine)) => machine,
        Some(Target::Browser) => {
            writeln!(
                err,
                "error: this is a page, which the browser debugs: `asterion dev` serves it"
            )?;
            return Ok(None);
        }
        None => return Ok(None),
    };
    let debugger = match find(speaks) {
        Ok(debugger) => debugger,
        Err(problem) => {
            writeln!(err, "error: {problem}")?;
            return Ok(None);
        }
    };
    let Some(program) = native::for_debugger(wanted.path, machine, wanted.test, err)? else {
        return Ok(None);
    };
    let folder = disk::temporary_path(&format!("asterion-debug-{}", process::id()));
    disk::create_new_folder(&folder)?;
    let program_path = folder.join("program");
    disk::write_executable(&program_path, &program)?;
    for (name, content) in FILES {
        disk::write(&folder.join(name), content.as_bytes())?;
    }
    let mut command = Command::new("sh");
    command.args(["-c", SHELL]).arg(&folder);
    match debugger {
        Debugger::Gdb => with_gdb(&mut command, &folder, speaks),
        Debugger::Lldb => with_lldb(&mut command, &folder),
    }
    if wanted.test.is_some() {
        // The program runs a test in a process of its own.
        command.args(debugger.follows());
    }
    command.arg(debugger.before_program());
    command.arg(program_path).args(&wanted.arguments);
    Ok(Some(command))
}

/// The arguments for gdb with its script.
fn with_gdb(command: &mut Command, folder: &Path, speaks: Speaks) {
    command.args(["gdb", "-q"]);
    if speaks == Speaks::Editor {
        command.args(["-i", "dap"]);
    }
    // gdb would ask whether it may load symbols of the system from the network.
    command.args(["-iex", "set debuginfod enabled off"]);
    command.arg("-x").arg(folder.join(FOR_GDB));
    if speaks == Speaks::Editor {
        command.args(["-ex", "python for_editor()"]);
    }
}

/// The arguments for lldb with its script.
fn with_lldb(command: &mut Command, folder: &Path) {
    let script = folder.join(FOR_LLDB);
    let import = format!("command script import {}", script.display());
    command.args(["lldb", "-o", &import]);
}
