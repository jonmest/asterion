//! Functions that every target has itself.

mod answering;
mod cell;
mod compress;
mod crypto;
mod functions;
mod grpc;
mod http;
mod numbers;
mod operations;
mod operators;
mod sqlite;
mod zones;

pub use answering::CallHandler;
pub use cell::CellOperation;
pub use compress::CompressOperation;
pub use crypto::CryptoOperation;
pub use functions::BuiltIn;
pub use grpc::GrpcOperation;
pub use http::HttpOperation;
pub use numbers::{CountOperation, NumberOperation};
pub use operations::{
    AsyncOperation, BitOperation, FloatOperation, RegexOperation, TextOperation, WrappingOperation,
};
pub use operators::{Arithmetic, Comparison};
pub use sqlite::SqliteOperation;
pub use zones::ZoneOperation;
