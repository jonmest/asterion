//! Functions that every target has itself.

mod crypto;
mod functions;
mod operations;

pub use crypto::CryptoOperation;
pub use functions::BuiltIn;
pub use operations::{
    AsyncOperation, BitOperation, FloatOperation, RegexOperation, TextOperation, WrappingOperation,
};
