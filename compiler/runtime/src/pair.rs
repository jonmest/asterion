//! The result of a function that can stop: a value and a stop signal.

/// A value and a stop signal, which a function gives back in two registers.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub(crate) struct Pair {
    /// The value.
    pub(crate) value: u64,
    /// Zero, or what stops the computation.
    pub(crate) status: u64,
}
