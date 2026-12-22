//! What compiled code calls for the effects of the system: standard output, error, and input, arguments
//! and environment variables, the clock, time zones, random bytes, files, other programs, the
//! network, and looking into the program itself.

use asterion_runtime_inspect as inspect;
use asterion_runtime_io as io;
use asterion_runtime_io::machine::{clock, env, input, random, zones};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::console;
use asterion_runtime_tasks as tasks;
use asterion_runtime_tasks::Request;
use asterion_runtime_values::text;

use crate::coverage;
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

pub(crate) extern "C" fn ast_env_zone() -> u64 {
    env::zone()
}

pub(crate) extern "C" fn ast_clock_now() -> u64 {
    clock::now()
}

pub(crate) extern "C" fn ast_clock_elapsed_nanos() -> u64 {
    clock::elapsed_nanos()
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

pub(crate) extern "C" fn ast_inspect_tasks() -> u64 {
    inspect::tasks()
}

pub(crate) extern "C" fn ast_debugger_tasks() -> u64 {
    text::new(&tasks::tasks_for_debugger())
}

pub(crate) extern "C" fn ast_inspect_processor(millis: u64) -> Pair {
    inspect::processor(millis)
}

pub(crate) extern "C" fn ast_inspect_memory() -> u64 {
    inspect::memory()
}

pub(crate) extern "C" fn ast_inspect_numbers() -> u64 {
    inspect::numbers(&super::clients::pools())
}

pub(crate) extern "C" fn ast_files_open(path: u64, mode: u64) -> Pair {
    io::file_open(path, mode)
}

pub(crate) extern "C" fn ast_files_read(file: u64, count: u64) -> Pair {
    io::file_read(file, count)
}

pub(crate) extern "C" fn ast_files_read_line(file: u64) -> Pair {
    io::file_read_line(file)
}

pub(crate) extern "C" fn ast_files_write(file: u64, bytes: u64) -> Pair {
    io::file_write(file, bytes)
}

pub(crate) extern "C" fn ast_files_seek(file: u64, position: u64) -> Pair {
    io::file_seek(file, position)
}

pub(crate) extern "C" fn ast_files_keep(file: u64) -> Pair {
    io::file_keep(file)
}

pub(crate) extern "C" fn ast_files_close(file: u64) -> Pair {
    io::file_close(file)
}

pub(crate) extern "C" fn ast_files_info(path: u64) -> Pair {
    io::file_info(path)
}

pub(crate) extern "C" fn ast_files_list(path: u64) -> Pair {
    io::file_list(path)
}

pub(crate) extern "C" fn ast_files_create_folder(path: u64) -> Pair {
    io::create_folder(path)
}

pub(crate) extern "C" fn ast_files_move(from: u64, to: u64) -> Pair {
    io::file_move(from, to)
}

pub(crate) extern "C" fn ast_files_remove(path: u64) -> Pair {
    io::file_remove(path)
}

pub(crate) extern "C" fn ast_files_entries(path: u64) -> Pair {
    io::file_entries(path)
}

pub(crate) extern "C" fn ast_files_permissions(path: u64) -> Pair {
    io::file_permissions(path)
}

pub(crate) extern "C" fn ast_files_set_permissions(path: u64, permissions: u64) -> Pair {
    io::file_set_permissions(path, permissions)
}

pub(crate) extern "C" fn ast_files_create_temporary_folder() -> Pair {
    io::create_temporary_folder()
}

pub(crate) extern "C" fn ast_files_remove_all(path: u64) -> Pair {
    io::file_remove_all(path)
}

pub(crate) extern "C" fn ast_processes_run(command: u64) -> Pair {
    io::process_run(command)
}

pub(crate) extern "C" fn ast_processes_start(command: u64) -> Pair {
    io::process_start(command)
}

pub(crate) extern "C" fn ast_processes_read(process: u64, from: u64, count: u64) -> Pair {
    io::process_read(process, from, count)
}

pub(crate) extern "C" fn ast_processes_read_line(process: u64, from: u64) -> Pair {
    io::process_read_line(process, from)
}

pub(crate) extern "C" fn ast_processes_write(process: u64, bytes: u64) -> Pair {
    io::process_write(process, bytes)
}

pub(crate) extern "C" fn ast_processes_end_input(process: u64) -> Pair {
    io::process_end_input(process)
}

pub(crate) extern "C" fn ast_processes_wait(process: u64) -> Pair {
    io::process_wait(process)
}

pub(crate) extern "C" fn ast_processes_stop(process: u64) -> Pair {
    io::process_stop(process)
}

pub(crate) extern "C" fn ast_net_listen(address: u64) -> Pair {
    io::net_listen(address)
}

pub(crate) extern "C" fn ast_net_accept(listener: u64) -> Pair {
    io::net_accept(listener)
}

pub(crate) extern "C" fn ast_net_connect(address: u64) -> Pair {
    io::net_connect(address)
}

pub(crate) extern "C" fn ast_net_connect_tls(address: u64) -> Pair {
    io::net_connect_tls(address)
}

pub(crate) extern "C" fn ast_net_read(connection: u64, count: u64) -> Pair {
    io::net_read(connection, count)
}

pub(crate) extern "C" fn ast_net_write(connection: u64, bytes: u64) -> Pair {
    io::net_write(connection, bytes)
}

pub(crate) extern "C" fn ast_net_close(connection: u64) -> Pair {
    io::net_close(connection)
}

pub(crate) extern "C" fn ast_net_stop(listener: u64) -> Pair {
    io::net_stop(listener)
}
