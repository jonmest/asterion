//! `asterion debug`: a program in the debugger that is installed, gdb or lldb (PRG-76).

mod command;
mod installed;

pub(crate) use command::{COMMAND, command, path, run};
