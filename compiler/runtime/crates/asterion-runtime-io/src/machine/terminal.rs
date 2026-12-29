//! The terminal of the standard output, error, and input (PRG-11).

use std::env;
use std::io::{self, IsTerminal};
use std::mem;
use std::sync::{Mutex, MutexGuard, PoisonError};

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::memory;
use asterion_runtime_panics::{console, failure};
use asterion_runtime_values::values;

/// How many columns a terminal has that does not say it.
const COLUMNS: u64 = 80;

/// `Console.terminal(part)`: `Some` of the columns and whether there are colors, or `None`.
#[must_use]
pub fn about(part: u64) -> u64 {
    let tag = Shape::from_word(memory::read(part, SHAPE)).map_or(0, |shape| shape.tag);
    let (is_terminal, file) = match tag {
        0 => (io::stdin().is_terminal(), libc::STDIN_FILENO),
        1 => (io::stdout().is_terminal(), libc::STDOUT_FILENO),
        _ => (io::stderr().is_terminal(), libc::STDERR_FILENO),
    };
    if !is_terminal {
        return values::fields(1, &[], 0);
    }
    let fields = [columns(file), u64::from(has_colors())];
    values::fields(0, &[values::fields(0, &fields, 0)], 1)
}

fn columns(file: libc::c_int) -> u64 {
    // SAFETY: an all-zero `winsize` is a valid value.
    let mut size: libc::winsize = unsafe { mem::zeroed() };
    // SAFETY: `size` is valid for writing, which this request does.
    let found = unsafe { libc::ioctl(file, libc::TIOCGWINSZ, &raw mut size) };
    if found == 0 && size.ws_col > 0 {
        u64::from(size.ws_col)
    } else {
        COLUMNS
    }
}

/// Whether nobody asked for a terminal without colors: <https://no-color.org>.
fn has_colors() -> bool {
    let is_set = |name| env::var_os(name).is_some_and(|value| !value.is_empty());
    !is_set("NO_COLOR") && env::var_os("TERM").is_none_or(|kind| kind != "dumb")
}

/// How the terminal was before it stopped to show what is typed.
static BEFORE: Mutex<Option<libc::termios>> = Mutex::new(None);

/// While it exists, the terminal does not show what is typed.
pub(super) struct Hidden(bool);

impl Hidden {
    pub(super) fn start() -> Hidden {
        // SAFETY: an all-zero `termios` is a valid value.
        let mut modes: libc::termios = unsafe { mem::zeroed() };
        // SAFETY: `modes` is valid for writing. Without a terminal, there is nothing to hide.
        if unsafe { libc::tcgetattr(libc::STDIN_FILENO, &raw mut modes) } != 0 {
            return Hidden(false);
        }
        *before() = Some(modes);
        failure::at_end(show);
        modes.c_lflag &= !libc::ECHO;
        // SAFETY: `modes` is what `tcgetattr` wrote, with one flag less.
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSAFLUSH, &raw const modes) };
        Hidden(true)
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        if self.0 {
            show();
            // The line end that was typed was not shown either.
            console::print_error(b"\n");
        }
    }
}

fn before() -> MutexGuard<'static, Option<libc::termios>> {
    BEFORE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets the terminal show what is typed, as it did before.
fn show() {
    if let Some(modes) = before().take() {
        // SAFETY: `modes` is what `tcgetattr` wrote.
        unsafe { libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw const modes) };
    }
}
