//! The functions that compiled code calls, one for each line of the list in `asterion-abi`. They
//! only pass their words on to the rest of the runtime library.

mod arrays;
mod clients;
mod compress;
mod crypto;
mod fibers;
mod http;
mod numbers;
mod objects;
mod panics;
mod regex;
mod system;
mod text;

pub(crate) use arrays::{
    ast_array_concat_owned, ast_array_concat_owned_wide, ast_array_concat_range_owned,
    ast_array_flatten, ast_array_flatten_wide, ast_array_from_list, ast_array_from_list_reversed,
    ast_array_from_list_reversed_wide, ast_array_from_list_wide, ast_array_insert_owned,
    ast_array_insert_owned_wide, ast_array_new, ast_array_new_wide, ast_array_places,
    ast_array_push_owned, ast_array_push_owned_wide, ast_array_remove_owned,
    ast_array_remove_owned_wide, ast_array_repeat, ast_array_repeat_wide, ast_array_reverse,
    ast_array_reverse_wide, ast_array_slice_owned, ast_array_slice_owned_wide, ast_array_sort_by,
    ast_array_sort_by_keys, ast_array_sort_by_keys_owned, ast_array_sort_by_owned,
    ast_array_take_owned, ast_array_take_owned_wide, ast_array_with_owned,
    ast_array_with_owned_wide, ast_array_with_room, ast_empty_place, ast_hash_both,
    ast_hash_double, ast_hash_text, ast_hash_word, ast_map_collect, ast_map_entries, ast_map_find,
    ast_map_hold, ast_map_key, ast_map_leaf, ast_map_like, ast_map_next_leaf, ast_map_picked,
    ast_map_put_owned, ast_map_revalued, ast_map_take, ast_map_unsorted, ast_map_value,
    ast_map_walk, ast_map_walk_on, ast_map_without_owned,
};
pub(crate) use asterion_runtime_tasks::{
    ast_async_answer, ast_async_cancel, ast_async_chance, ast_async_channel, ast_async_check,
    ast_async_close, ast_async_elapsed, ast_async_lock, ast_async_locked, ast_async_locked_now,
    ast_async_publish, ast_async_publisher, ast_async_receive, ast_async_scope, ast_async_send,
    ast_async_simulate, ast_async_sleep, ast_async_spawn, ast_async_subscribe,
    ast_async_subscribers, ast_async_timeout, ast_async_try_send, ast_async_wait, ast_defer_enter,
    ast_defer_leave, ast_stop_replaced, ast_turn_give, ast_turn_new, ast_turn_take,
    ast_with_system,
};
pub(crate) use clients::{
    ast_database_apply, ast_database_begin, ast_database_close, ast_database_close_rows,
    ast_database_commit, ast_database_copy_rows, ast_database_finish, ast_database_next_rows,
    ast_database_open_rows, ast_database_run_query, ast_grpc_call_handler, ast_grpc_done,
    ast_grpc_end, ast_grpc_ended, ast_grpc_head, ast_grpc_listen, ast_grpc_next, ast_grpc_open,
    ast_grpc_panic, ast_grpc_receive, ast_grpc_send, ast_grpc_start, ast_grpc_stop,
    ast_grpc_stop_server, ast_grpc_trail, ast_kafka_again, ast_kafka_age, ast_kafka_changes,
    ast_kafka_close, ast_kafka_close_reader, ast_kafka_done, ast_kafka_join, ast_kafka_keep,
    ast_kafka_lag, ast_kafka_leave, ast_kafka_next, ast_kafka_next_batch, ast_kafka_next_read,
    ast_kafka_open, ast_kafka_open_reader, ast_kafka_trouble, ast_postgres_create_test_database,
    ast_postgres_next_notification, ast_postgres_open, ast_postgres_open_test_database,
    ast_postgres_remove_test_database, ast_postgres_start_listening, ast_postgres_stop_listening,
    ast_postgres_unchecked, ast_sqlite_memory, ast_sqlite_open, finish_grpc, finish_kafka,
};
pub(crate) use compress::{
    ast_compress_add, ast_compress_crc32, ast_compress_pack_cached, ast_compress_problem,
    ast_compress_start, ast_compress_take,
};
pub(crate) use crypto::{
    ast_crypto_digest, ast_crypto_digest_add, ast_crypto_digest_end, ast_crypto_digest_start,
    ast_crypto_hide, ast_crypto_hkdf, ast_crypto_hmac, ast_crypto_open, ast_crypto_public_key,
    ast_crypto_same, ast_crypto_seal, ast_crypto_sign, ast_crypto_slow_key, ast_crypto_verify,
};
pub(crate) use fibers::{
    ast_catch_panic, ast_fiber_free, ast_fiber_new, ast_fiber_resume, ast_fiber_start,
    ast_fiber_suspend, ast_rested, ast_rests_add, ast_rests_free, ast_rests_new, ast_rests_run,
};
pub(crate) use http::{
    ast_http_answer, ast_http_answering, ast_http_ask, ast_http_asked, ast_http_begin,
    ast_http_begin_call, ast_http_call_handler, ast_http_clause_stopped, ast_http_close,
    ast_http_drain, ast_http_finish, ast_http_leave, ast_http_listen, ast_http_next,
    ast_http_panic, ast_http_read, ast_http_reply, ast_http_stop, ast_http_write,
    ast_notices_begin, ast_notices_end, ast_notices_forget, ast_notices_next, ast_notices_next_now,
    ast_notices_say,
};
pub(crate) use numbers::{
    ast_fits, ast_float_acos, ast_float_asin, ast_float_atan, ast_float_atan2, ast_float_cos,
    ast_float_exp, ast_float_hypot, ast_float_ln, ast_float_log2, ast_float_log10, ast_float_pow,
    ast_float_remainder, ast_float_sin, ast_float_tan, ast_float_text, ast_integer_text,
    ast_number_with_point, ast_parse_base, ast_read_float, ast_read_integer, ast_shift_too_wide,
};
pub(crate) use objects::{
    ast_alloc, ast_callee_handlers, ast_cell_read, ast_cell_read_word, ast_cell_replace,
    ast_cell_replace_word, ast_cell_swap, ast_cell_swap_word, ast_drop, ast_handler,
    ast_make_static, ast_release, ast_retain, ast_retain_shared, ast_row_handlers, ast_share,
};
pub(crate) use panics::{
    ast_division_by_zero, ast_failed_in_test, ast_no_element, ast_overflow, ast_panic,
};
pub(crate) use regex::{
    ast_regex_group_names, ast_regex_is_match, ast_regex_matches, ast_regex_valid,
};
pub(crate) use system::{
    ast_clock_elapsed, ast_clock_now, ast_clock_zone, ast_debugger_tasks, ast_env_args,
    ast_env_var, ast_env_vars, ast_files_change_dates, ast_files_close, ast_files_copy_file,
    ast_files_copy_tree, ast_files_create_folder, ast_files_create_hard_link,
    ast_files_create_link, ast_files_create_temporary_folder, ast_files_entries,
    ast_files_file_info, ast_files_folder, ast_files_info, ast_files_keep, ast_files_link_info,
    ast_files_lock, ast_files_lock_now, ast_files_move, ast_files_next_changes,
    ast_files_next_entry, ast_files_open, ast_files_position, ast_files_read, ast_files_read_at,
    ast_files_read_line, ast_files_read_link, ast_files_real_path, ast_files_remove,
    ast_files_remove_all, ast_files_replace, ast_files_seek, ast_files_set_owner,
    ast_files_set_permissions, ast_files_set_size, ast_files_space, ast_files_start_walk,
    ast_files_start_watch, ast_files_sync, ast_files_unlock, ast_files_write, ast_files_write_at,
    ast_inspect_memory, ast_inspect_numbers, ast_inspect_processor, ast_inspect_tasks,
    ast_net_accept, ast_net_close, ast_net_connect, ast_net_connect_tls, ast_net_listen,
    ast_net_read, ast_net_stop, ast_net_write, ast_print, ast_print_bytes, ast_print_error,
    ast_print_error_line, ast_processes_end_input, ast_processes_read, ast_processes_run,
    ast_processes_signal, ast_processes_start, ast_processes_stop, ast_processes_wait,
    ast_processes_write, ast_random_bytes, ast_reached, ast_read_bytes, ast_read_line,
    ast_read_secret, ast_terminal, ast_test_note, ast_test_remark, ast_test_seed,
    ast_zone_is_known, ast_zone_names, ast_zone_offset,
};
pub(crate) use text::{
    ast_bytes_from_base64, ast_bytes_from_hex, ast_bytes_to_base64, ast_bytes_to_hex,
    ast_char_is_letter, ast_char_text, ast_digits_in_base, ast_digits_in_base_signed,
    ast_is_decimal_number, ast_is_whole_number, ast_json_text, ast_quote, ast_quote_character,
    ast_text_append_f64, ast_text_append_i64, ast_text_append_json_escaped, ast_text_append_owned,
    ast_text_append_u64, ast_text_bytes, ast_text_char_count, ast_text_chars, ast_text_compare,
    ast_text_contains, ast_text_ends_with, ast_text_equal, ast_text_find, ast_text_from_bytes,
    ast_text_from_bytes_part, ast_text_from_chars, ast_text_from_percent,
    ast_text_from_percent_exactly, ast_text_html_plain, ast_text_join, ast_text_join_parts,
    ast_text_join_six, ast_text_join_three, ast_text_json_escaped, ast_text_lines,
    ast_text_pad_end, ast_text_pad_start, ast_text_part, ast_text_repeat, ast_text_replace,
    ast_text_rfind, ast_text_skip, ast_text_split, ast_text_split_first, ast_text_split_last,
    ast_text_stands_at, ast_text_starts_with, ast_text_take, ast_text_to_html, ast_text_to_lower,
    ast_text_to_percent, ast_text_to_upper, ast_text_trim, ast_text_trim_end, ast_text_trim_start,
    ast_text_unit, ast_text_until, ast_text_without_end, ast_text_without_start, ast_text_words,
};
