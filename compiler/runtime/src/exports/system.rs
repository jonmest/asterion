//! What compiled code calls for the effects of the system: standard output, error, and input, arguments
//! and environment variables, the clock, random bytes, digests, keys of passwords, files, and the
//! network.

use asterion_runtime_io as io;
use asterion_runtime_io::machine::{clock, digests, env, input, passwords, random};
use asterion_runtime_io::reactor;
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_panics::console;
use asterion_runtime_values::{bytes, text};

pub(crate) extern "C" fn ast_print_line(text: u64) {
    console::print(text::bytes(text), console::Ending::Line);
}

pub(crate) extern "C" fn ast_print(text: u64) {
    console::print(text::bytes(text), console::Ending::Nothing);
}

pub(crate) extern "C" fn ast_print_error_line(text: u64) {
    console::print_error_line(text::bytes(text));
}

pub(crate) extern "C" fn ast_is_error_terminal() -> u64 {
    u64::from(console::is_error_terminal())
}

pub(crate) extern "C" fn ast_read_line() -> u64 {
    input::read_line()
}

pub(crate) extern "C" fn ast_read_all() -> u64 {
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

pub(crate) extern "C" fn ast_random_bytes(count: u64) -> u64 {
    random::bytes(count)
}

pub(crate) extern "C" fn ast_password_key(password: u64, salt: u64) -> Pair {
    let password = text::bytes(password).to_vec();
    let salt = bytes::to_vec(salt);
    let waited = reactor::wait_blocking(move || passwords::derive(&password, &salt));
    results::answer(waited, |key| bytes::array(&key))
}

pub(crate) extern "C" fn ast_digest_sha256(bytes: u64) -> u64 {
    digests::sha256(bytes)
}

pub(crate) extern "C" fn ast_digest_hmac_sha256(key: u64, bytes: u64) -> u64 {
    digests::hmac_sha256(key, bytes)
}

pub(crate) extern "C" fn ast_password_same(made: u64, key: u64) -> u64 {
    u64::from(passwords::same(made, key))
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

pub(crate) extern "C" fn ast_files_close(file: u64) {
    io::file_close(file);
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

pub(crate) extern "C" fn ast_files_rename(from: u64, to: u64) -> Pair {
    io::file_rename(from, to)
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

pub(crate) extern "C" fn ast_net_listen(address: u64) -> Pair {
    io::net_listen(address)
}

pub(crate) extern "C" fn ast_net_accept(listener: u64) -> Pair {
    io::net_accept(listener)
}

pub(crate) extern "C" fn ast_net_connect(address: u64) -> Pair {
    io::net_connect(address)
}

pub(crate) extern "C" fn ast_net_read(connection: u64, count: u64) -> Pair {
    io::net_read(connection, count)
}

pub(crate) extern "C" fn ast_net_write(connection: u64, bytes: u64) -> Pair {
    io::net_write(connection, bytes)
}

pub(crate) extern "C" fn ast_net_close(connection: u64) {
    io::net_close(connection);
}

pub(crate) extern "C" fn ast_net_stop(listener: u64) {
    io::net_stop(listener);
}
