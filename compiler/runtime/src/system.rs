//! The system effects: files and the network are in `asterion-runtime-io`, the web in
//! `asterion-runtime-http`.

pub(crate) use asterion_runtime_io::{
    create_folder, file_close, file_info, file_list, file_open, file_read, file_read_line,
    file_remove, file_rename, file_seek, file_write, net_accept, net_close, net_connect,
    net_listen, net_read, net_stop, net_write,
};
