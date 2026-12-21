//! A brotli decoder whose input arrives in parts.

use std::io::{self, Read};

use brotli_decompressor::Decompressor;

use super::body::Available;

/// How large the input buffer of the brotli decoder is.
const BUFFER: usize = 4096;

/// The decoder of a brotli stream.
pub(super) struct Brotli(Decompressor<Available>);

impl Brotli {
    /// A decoder with no bytes yet.
    pub(super) fn new() -> Brotli {
        Brotli(Decompressor::new(Available::new(), BUFFER))
    }

    /// Adds `bytes` to what the decoder may read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        self.0.get_mut().feed(bytes);
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        self.0.get_mut().finish();
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    pub(super) fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.0.read(out)
    }
}
