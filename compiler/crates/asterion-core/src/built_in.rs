//! Functions that every target has itself.

mod compress;
mod crypto;
mod functions;
mod grpc;
mod operations;
mod sqlite;

pub use compress::CompressOperation;
pub use crypto::CryptoOperation;
pub use functions::BuiltIn;
pub use grpc::GrpcOperation;
pub use operations::{
    AsyncOperation, BitOperation, FloatOperation, RegexOperation, TextOperation, WrappingOperation,
};
pub use sqlite::SqliteOperation;
