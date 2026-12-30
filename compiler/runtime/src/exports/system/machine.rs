//! What compiled code calls for the effects of the system: standard output, error, and input, arguments
//! and environment variables, the clock, time zones, random bytes, and looking into the program itself.

use asterion_runtime_inspect as inspect;

use asterion_runtime_io::machine::{clock, env, input, output, random, terminal, zones};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::{console, notes};
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Request;
use asterion_runtime_values::{bytes, text};

use crate::coverage;
use crate::exports::clients;
use crate::stopping;
use crate::tests;

pub(crate) extern "C" fn ast_reached(point: u64) {
    coverage::reached(point);
}

pub(crate) extern "C" fn ast_print(text: u64) -> Pair {
    print(text::bytes(text))
}

pub(crate) extern "C" fn ast_print_bytes(array: u64) -> Pair {
    print(&bytes::to_vec(array))
}

/// Writes to standard output. If it is lost, the program stops (PRG-11).
fn print(bytes: &[u8]) -> Pair {
    match output::print(bytes) {
        Ok(()) => {}
        Err(console::Lost::Closed) => stopping::ask(Request::Signal(libc::SIGPIPE)),
        Err(console::Lost::Failed) => stopping::ask(Request::LostOutput),
    }
    tasks::after_writing()
}

pub(crate) extern "C" fn ast_print_error_line(text: u64) -> Pair {
    output::print_error(&[text::bytes(text), b"\n"].concat());
    tasks::after_writing()
}

pub(crate) extern "C" fn ast_print_error(text: u64) -> Pair {
    let text = text::bytes(text);
    // What the runtime library says has the style of the log of the program from then on.
    notes::follow(text);
    output::print_error(text);
    tasks::after_writing()
}

pub(crate) extern "C" fn ast_terminal(part: u64) -> u64 {
    terminal::about(part)
}

pub(crate) extern "C" fn ast_read_line() -> Pair {
    input::read_line()
}

pub(crate) extern "C" fn ast_read_bytes(count: u64) -> Pair {
    input::read_bytes(count)
}

pub(crate) extern "C" fn ast_read_secret() -> Pair {
    input::read_secret()
}

pub(crate) extern "C" fn ast_env_args() -> u64 {
    env::args()
}

pub(crate) extern "C" fn ast_env_var(name: u64) -> u64 {
    env::var(name)
}

pub(crate) extern "C" fn ast_env_vars() -> u64 {
    env::vars()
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

pub(crate) extern "C" fn ast_test_note(text: u64) {
    tests::note(&text::string(text));
}

pub(crate) extern "C" fn ast_test_remark(text: u64) {
    tests::remark(&text::string(text));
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
