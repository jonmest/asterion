//! The effects of the system: files and the network (PRG-13, PRG-17), the reactor that they wait
//! on (decision 0029), other programs (PRG-60), and the effects that need no reactor: the clock, arguments and environment
//! variables, standard input, and random bytes (PRG-11, PRG-12, PRG-14, PRG-15).

pub mod addresses;
mod files;
pub mod handles;
pub mod machine;
mod net;
mod processes;
pub mod race;
pub mod reactor;
pub mod results;
#[cfg(feature = "tls")]
pub mod tls;

pub use files::{
    close as file_close, create_folder, create_temporary_folder, entries as file_entries,
    info as file_info, keep as file_keep, list as file_list, move_to as file_move,
    open as file_open, permissions as file_permissions, read as file_read,
    read_line as file_read_line, remove as file_remove, remove_all as file_remove_all,
    seek as file_seek, set_permissions as file_set_permissions, unused as file_unused,
    write as file_write,
};
pub use net::{
    accept as net_accept, close as net_close, connect as net_connect,
    connect_tls as net_connect_tls, listen as net_listen, read as net_read, stop as net_stop,
    unused_connection as net_unused_connection, unused_listener as net_unused_listener,
    write as net_write,
};
pub use processes::{
    end_all as end_processes, end_all_now as end_processes_now, end_input as process_end_input,
    read as process_read, read_line as process_read_line, run as process_run,
    start as process_start, stop as process_stop, unused as process_unused, wait as process_wait,
    write as process_write,
};
