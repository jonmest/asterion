//! A brotli decoder whose input arrives in parts.

use std::io::{self, Read};

use brotli_decompressor::BrotliDecoderParameter::BROTLI_DECODER_PARAM_LARGE_WINDOW;
use brotli_decompressor::Decompressor;

use crate::input::Input;

/// How large the input buffer of the brotli decoder is.
const BUFFER: usize = 4096;

/// The decoder of a brotli stream.
pub(super) struct Brotli(Decompressor<Input>);

impl Brotli {
    /// A decoder with no bytes yet. It takes windows of up to 16 MB, as RFC 7932 has them, and not
    /// the larger ones of up to 1 GB, which the library would take as well and browsers do not.
    pub(super) fn new() -> Brotli {
        let mut decoder = Decompressor::new(Input::new(), BUFFER);
        decoder.set_parameter(BROTLI_DECODER_PARAM_LARGE_WINDOW, 0);
        Brotli(decoder)
    }

    /// Adds `bytes` to what the decoder may read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        self.0.get_mut().feed(bytes);
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        self.0.get_mut().finish();
    }

    /// Whether bytes came after the end. The library says so when it is asked for more once again.
    pub(super) fn has_rest(&mut self) -> bool {
        !self.0.get_ref().peek().is_empty() || self.0.read(&mut [0]).is_err()
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    pub(super) fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.0.read(out)
    }
}
