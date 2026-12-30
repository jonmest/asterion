//! What compiled code calls for the effects of the system.

mod files;
mod machine;
mod others;

pub(crate) use files::{
    ast_files_change_dates, ast_files_close, ast_files_copy_file, ast_files_copy_tree,
    ast_files_create_folder, ast_files_create_hard_link, ast_files_create_link,
    ast_files_create_temporary_folder, ast_files_entries, ast_files_file_info, ast_files_folder,
    ast_files_info, ast_files_keep, ast_files_link_info, ast_files_lock, ast_files_lock_now,
    ast_files_move, ast_files_next_changes, ast_files_next_entry, ast_files_open,
    ast_files_position, ast_files_read, ast_files_read_at, ast_files_read_line,
    ast_files_read_link, ast_files_real_path, ast_files_remove, ast_files_remove_all,
    ast_files_replace, ast_files_seek, ast_files_set_owner, ast_files_set_permissions,
    ast_files_set_size, ast_files_space, ast_files_start_walk, ast_files_start_watch,
    ast_files_sync, ast_files_unlock, ast_files_write, ast_files_write_at,
};
pub(crate) use machine::{
    ast_clock_elapsed, ast_clock_now, ast_clock_zone, ast_debugger_tasks, ast_env_args,
    ast_env_var, ast_env_vars, ast_inspect_memory, ast_inspect_numbers, ast_inspect_processor,
    ast_inspect_tasks, ast_print, ast_print_bytes, ast_print_error, ast_print_error_line,
    ast_random_bytes, ast_reached, ast_read_bytes, ast_read_line, ast_read_secret, ast_terminal,
    ast_test_note, ast_test_remark, ast_test_seed, ast_zone_is_known, ast_zone_names,
    ast_zone_offset,
};
pub(crate) use others::{
    ast_net_accept, ast_net_close, ast_net_connect, ast_net_connect_tls, ast_net_listen,
    ast_net_read, ast_net_stop, ast_net_write, ast_processes_end_input, ast_processes_read,
    ast_processes_run, ast_processes_signal, ast_processes_start, ast_processes_stop,
    ast_processes_wait, ast_processes_write,
};
