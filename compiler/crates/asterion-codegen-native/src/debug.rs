//! What a debugger reads: DWARF, the format that gdb and lldb know, and an executable in which they
//! find it (PRG-76, `design/decisions/0060-debuggers.md`). Only a program that is built for a
//! debugger has any of this.

mod bytes;
mod code;
mod describe;
mod executable;
mod frames;
mod info;
mod lines;
mod looks;
mod types;
mod watch;

pub(crate) use self::code::Code;
pub(crate) use self::describe::{Built, for_debugger};
pub(crate) use self::executable::Start;
pub(crate) use self::watch::{NextRound, Watch, Watched};
