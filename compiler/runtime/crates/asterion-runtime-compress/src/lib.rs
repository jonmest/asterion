//! Making bytes smaller and back: the decoders of the client of HTTP (PRG-16), and what
//! `std/encoding/compress` calls (PRG-73), on `flate2`, `brotli`, and `ruzstd`.

mod decoding;
mod input;

#[cfg(feature = "full")]
mod encoding;
#[cfg(feature = "full")]
mod worker;

pub use decoding::{Decoder, Encoding};
#[cfg(feature = "full")]
pub use worker::{add, crc32, freed, pack_cached, problem, start, take};
