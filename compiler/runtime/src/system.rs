//! The system effects that wait: files and the network (PRG-13, PRG-17), and the reactor that
//! they wait on (decision 0029).

mod addresses;
mod files;
mod net;
mod race;
mod reactor;
mod results;

pub(crate) use files::{
    close as file_close, create_folder, info as file_info, list as file_list, open as file_open,
    read as file_read, read_line as file_read_line, remove as file_remove, rename as file_rename,
    seek as file_seek, write as file_write,
};
pub(crate) use net::{
    accept as net_accept, close as net_close, connect as net_connect, listen as net_listen,
    read as net_read, stop as net_stop, write as net_write,
};
