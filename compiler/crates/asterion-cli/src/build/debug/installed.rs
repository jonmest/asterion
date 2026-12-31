//! Which debugger is installed.

use std::fmt;
use std::process::Command;

use super::command::Speaks;

/// The first version of gdb that speaks with an editor itself.
const FIRST_FOR_EDITORS: u32 = 14;

/// A debugger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Debugger {
    Gdb,
    Lldb,
}

impl Debugger {
    /// The arguments with which it goes on with a process that the program starts.
    pub(super) fn follows(self) -> [&'static str; 2] {
        match self {
            Debugger::Gdb => ["-ex", "set follow-fork-mode child"],
            Debugger::Lldb => ["-o", "settings set target.process.follow-fork-mode child"],
        }
    }

    /// The argument before the program and its own arguments.
    pub(super) fn before_program(self) -> &'static str {
        match self {
            Debugger::Gdb => "--args",
            Debugger::Lldb => "--",
        }
    }
}

/// Why there is no debugger to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Missing {
    /// Neither is installed.
    Both,
    /// gdb is needed for an editor, and this is what is installed.
    ForEditor(Option<u32>),
}

impl fmt::Display for Missing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Missing::Both => formatter.write_str(
                "`asterion debug` needs gdb or lldb, and neither is installed: install the package \
                 `gdb` or `lldb` of your system",
            ),
            Missing::ForEditor(None) => write!(
                formatter,
                "debugging in an editor needs gdb {FIRST_FOR_EDITORS} or later, which is not \
                 installed: install the package `gdb` of your system"
            ),
            Missing::ForEditor(Some(version)) => write!(
                formatter,
                "debugging in an editor needs gdb {FIRST_FOR_EDITORS} or later, but gdb {version} \
                 is installed: `asterion debug` in a terminal works with it"
            ),
        }
    }
}

/// The debugger to use: gdb if it is there, because it knows more of a program in Asterion.
pub(super) fn find(speaks: Speaks) -> Result<Debugger, Missing> {
    let gdb = first_line("gdb").map(|line| version(&line));
    match (speaks, gdb) {
        (Speaks::Terminal, Some(_)) => Ok(Debugger::Gdb),
        (Speaks::Terminal, None) => match first_line("lldb") {
            Some(_) => Ok(Debugger::Lldb),
            None => Err(Missing::Both),
        },
        (Speaks::Editor, Some(version)) if version >= FIRST_FOR_EDITORS => Ok(Debugger::Gdb),
        (Speaks::Editor, version) => Err(Missing::ForEditor(version)),
    }
}

/// The first line that a program says about its version, if it is installed.
fn first_line(program: &str) -> Option<String> {
    let said = Command::new(program).arg("--version").output().ok()?;
    let said = String::from_utf8_lossy(&said.stdout).into_owned();
    Some(said.lines().next().unwrap_or_default().to_owned())
}

/// The first part of the version at the end of a line, such as
/// `GNU gdb (Ubuntu 15.1-1ubuntu1~24.04.1) 15.1`, or 0 if there is none.
fn version(line: &str) -> u32 {
    let last = line.rsplit(' ').next().unwrap_or_default();
    let first = last.split('.').next().unwrap_or_default();
    first.parse().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::version;

    // [PRG-76]
    #[test]
    fn the_version_of_gdb_is_at_the_end_of_its_line() {
        assert_eq!(version("GNU gdb (Ubuntu 15.1-1ubuntu1~24.04.1) 15.1"), 15);
        assert_eq!(version("GNU gdb (GDB) 14.2"), 14);
        assert_eq!(version("GNU gdb (GDB) Fedora Linux 16.3-1.fc42"), 16);
        assert_eq!(version("something else"), 0);
    }
}
