//! What other programs send with `notify`, and the operations with which a program hears it.

mod heard;
pub(crate) mod operations;

pub(crate) use heard::Listening;
