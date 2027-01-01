//! Programs that use a server: databases, messages, accounts, and calls of gRPC, with the modules that
//! `asterion proto` makes for them.

mod compiled;
mod dynamo;
mod grpc;
mod grpc_sharing;
mod kafka;
pub(crate) mod postgres;
mod proto;
mod redis;
mod sign_in;
mod sqlite;
mod stopped;
