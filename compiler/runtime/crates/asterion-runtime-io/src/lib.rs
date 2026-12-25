//! The effects of the system: files and the network (PRG-13, PRG-17), the reactor that they wait
//! on (decision 0029), other programs (PRG-60), and the effects that need no reactor: the clock, arguments and environment
//! variables, standard input, and random bytes (PRG-11, PRG-12, PRG-14, PRG-15).

pub mod addresses;
pub mod files;
pub mod handles;
pub mod machine;
pub mod names;
mod net;
mod processes;
pub mod race;
pub mod reactor;
pub mod results;
mod servers;
#[cfg(feature = "tls")]
pub mod tls;

pub use net::{
    accept as net_accept, close as net_close, connect as net_connect,
    connect_tls as net_connect_tls, listen as net_listen, read as net_read, stop as net_stop,
    unused_connection as net_unused_connection, unused_listener as net_unused_listener,
    write as net_write,
};
pub use processes::{
    end_all as end_processes, end_all_now as end_processes_now, end_input as process_end_input,
    read as process_read, run as process_run, signal as process_signal, start as process_start,
    stop as process_stop, unused as process_unused, wait as process_wait, write as process_write,
};
pub use servers::{ending, places, quiet};
