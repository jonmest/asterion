//! Decoders that take their bytes in parts.

#[cfg(feature = "full")]
mod brotli;
mod chain;
mod deflate;
mod gzip;
#[cfg(feature = "full")]
mod xxh64;
#[cfg(feature = "full")]
mod zstd;

pub use chain::{Decoder, Encoding};
