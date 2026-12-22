//! Decoding of answers whose header `content-encoding` is `gzip`, `deflate`, `br`, or `zstd`, as
//! `fetch` of Node decodes them (PRG-16), with the decoders of `asterion-runtime-compress`. The body
//! is decoded as its parts arrive, so that it is never all in memory at once.

mod body;
mod codings;

pub(crate) use body::AnswerBody;
pub(crate) use codings::encodings_of;
