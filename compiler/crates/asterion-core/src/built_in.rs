//! Functions that every target has itself.

mod cell;
mod coding;
mod collections;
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

pub use cell::CellOperation;
pub use coding::CodingOperation;
pub use collections::CollectionOperation;
pub use compress::CompressOperation;
pub use crypto::CryptoOperation;
pub use functions::{BuiltIn, TestOperation};
pub use grpc::GrpcOperation;
pub use http::{HttpOperation, NoticeOperation};
pub use numbers::{
    CheckedOperation, CountOperation, NumberOperation, SaturatingOperation, WholeOperation,
};
pub use operations::{
    AsyncOperation, BitOperation, FloatOperation, RegexOperation, RunOperation, TextOperation,
    WrappingOperation,
};
pub use operators::{Arithmetic, Comparison};
pub use sqlite::SqliteOperation;
pub use zones::ZoneOperation;
