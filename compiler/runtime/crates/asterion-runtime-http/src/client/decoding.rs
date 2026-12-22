//! Decoding of answers whose header `content-encoding` is `gzip`, `deflate`, `br`, or `zstd`, as
//! `fetch` of Node decodes them (PRG-16). The body is decoded as its parts arrive, so that it is
//! never all in memory at once.

mod body;
#[cfg(feature = "compression")]
mod brotli;
mod codings;
mod deflate;
mod gzip;
#[cfg(feature = "compression")]
mod zstd;

pub(crate) use body::AnswerBody;
pub(crate) use codings::encodings_of;
