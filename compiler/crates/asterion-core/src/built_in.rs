//! Functions that every target has itself.

mod functions;
mod operations;

pub use functions::BuiltIn;
pub use operations::{
    AsyncOperation, BitOperation, FloatOperation, RegexOperation, TextOperation, WrappingOperation,
};
