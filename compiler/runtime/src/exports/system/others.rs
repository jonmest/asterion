//! What compiled code calls for other programs (PRG-60) and for the network (PRG-17).

use asterion_runtime_io as io;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_processes_run(command: u64) -> Pair {
    io::process_run(command)
}

pub(crate) extern "C" fn ast_processes_start(command: u64) -> Pair {
    io::process_start(command)
}

pub(crate) extern "C" fn ast_processes_read(process: u64, errors: u64, count: u64) -> Pair {
    io::process_read(process, errors, count)
}

pub(crate) extern "C" fn ast_processes_signal(process: u64, signal: u64) -> Pair {
    io::process_signal(process, signal)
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

pub(crate) extern "C" fn ast_net_listen(address: u64, notices: u64) -> Pair {
    io::net_listen(address, notices)
}

pub(crate) extern "C" fn ast_net_accept(listener: u64) -> Pair {
    io::net_accept(listener)
}

pub(crate) extern "C" fn ast_net_connect(address: u64, millis: u64) -> Pair {
    io::net_connect(address, millis)
}

pub(crate) extern "C" fn ast_net_connect_tls(address: u64, millis: u64) -> Pair {
    io::net_connect_tls(address, millis)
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
