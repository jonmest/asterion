//! What compiled code calls for the effects of the system: standard output, error, and input, arguments
//! and environment variables, the clock, time zones, random bytes, and looking into the program itself.

use asterion_runtime_inspect as inspect;

use asterion_runtime_io::machine::{clock, env, input, random, zones};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::console;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Request;
use asterion_runtime_values::text;

use crate::coverage;
use crate::exports::clients;
use crate::stopping;

pub(crate) extern "C" fn ast_reached(point: u64) {
    coverage::reached(point);
}

pub(crate) extern "C" fn ast_print_line(text: u64) -> Pair {
    print(text, console::Ending::Line)
}

pub(crate) extern "C" fn ast_print(text: u64) -> Pair {
    print(text, console::Ending::Nothing)
}

/// Writes text to standard output. If it is lost, the program stops (PRG-11).
fn print(text: u64, ending: console::Ending) -> Pair {
    match console::print(text::bytes(text), ending) {
        Ok(()) => {}
        Err(console::Lost::Closed) => stopping::ask(Request::Signal(libc::SIGPIPE)),
        Err(console::Lost::Failed) => stopping::ask(Request::LostOutput),
    }
    tasks::after_writing()
}

pub(crate) extern "C" fn ast_print_error_line(text: u64) -> Pair {
    console::print_error_line(text::bytes(text));
    tasks::after_writing()
}

pub(crate) extern "C" fn ast_print_error(text: u64) -> Pair {
    console::print_error(text::bytes(text));
    tasks::after_writing()
}

pub(crate) extern "C" fn ast_is_output_terminal() -> u64 {
    u64::from(console::is_output_terminal())
}

pub(crate) extern "C" fn ast_is_error_terminal() -> u64 {
    u64::from(console::is_error_terminal())
}

pub(crate) extern "C" fn ast_read_line() -> Pair {
    input::read_line()
}

pub(crate) extern "C" fn ast_read_all() -> Pair {
    input::read_all()
}

pub(crate) extern "C" fn ast_env_args() -> u64 {
    env::args()
}

pub(crate) extern "C" fn ast_env_var(name: u64) -> u64 {
    env::var(name)
}

pub(crate) extern "C" fn ast_clock_now() -> u64 {
    clock::now()
}

pub(crate) extern "C" fn ast_clock_elapsed() -> u64 {
    clock::elapsed()
}

pub(crate) extern "C" fn ast_clock_zone() -> u64 {
    clock::zone()
}

pub(crate) extern "C" fn ast_random_bytes(count: u64) -> u64 {
    random::bytes(count)
}

pub(crate) extern "C" fn ast_test_seed() -> u64 {
    env::test_seed()
}

pub(crate) extern "C" fn ast_zone_is_known(name: u64) -> u64 {
    u64::from(zones::is_known(name))
}

pub(crate) extern "C" fn ast_zone_offset(name: u64, seconds: u64) -> u64 {
    zones::offset(name, seconds.cast_signed()).cast_unsigned()
}

pub(crate) extern "C" fn ast_zone_names() -> u64 {
    zones::names()
}

pub(crate) extern "C" fn ast_inspect_tasks() -> u64 {
    inspect::tasks()
}

pub(crate) extern "C" fn ast_debugger_tasks() -> u64 {
    text::new(&tasks::tasks_for_debugger())
}

pub(crate) extern "C" fn ast_inspect_processor(micros: u64) -> Pair {
    inspect::processor(micros)
}

pub(crate) extern "C" fn ast_inspect_memory() -> u64 {
    inspect::memory()
}

pub(crate) extern "C" fn ast_inspect_numbers() -> u64 {
    inspect::numbers(&clients::pools())
}
