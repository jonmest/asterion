//! The clients of other servers.

mod databases;
mod grpc;
mod kafka;

pub(crate) use databases::{
    ast_database_begin, ast_database_close, ast_database_commit, ast_database_finish,
    ast_database_run, ast_postgres_open, ast_sqlite_memory, ast_sqlite_open, pools,
};
pub(crate) use grpc::{
    ast_grpc_call_handler, ast_grpc_done, ast_grpc_end, ast_grpc_head, ast_grpc_listen,
    ast_grpc_next, ast_grpc_open, ast_grpc_receive, ast_grpc_send, ast_grpc_start, ast_grpc_stop,
    ast_grpc_stop_server, ast_grpc_trail, finish_grpc,
};
pub(crate) use kafka::{
    ast_kafka_again, ast_kafka_age, ast_kafka_changes, ast_kafka_close, ast_kafka_close_reader,
    ast_kafka_done, ast_kafka_join, ast_kafka_keep, ast_kafka_lag, ast_kafka_leave, ast_kafka_next,
    ast_kafka_next_batch, ast_kafka_next_notice, ast_kafka_next_read, ast_kafka_open,
    ast_kafka_open_reader, ast_kafka_say, ast_kafka_take_notices, ast_kafka_trouble,
    finish as finish_kafka,
};
