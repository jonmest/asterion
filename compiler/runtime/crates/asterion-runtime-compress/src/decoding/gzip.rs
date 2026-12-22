//! A gzip decoder whose input arrives in parts.

use std::io::{self, Read};
use std::mem;

use flate2::bufread::GzDecoder;

use crate::input::Input;

/// The decoder of a gzip stream, which has one member or several one after another.
pub(super) struct Gzip(GzDecoder<Input>);

impl Gzip {
    /// A decoder with no bytes yet.
    pub(super) fn new() -> Gzip {
        Gzip(GzDecoder::new(Input::new()))
    }

    /// Adds `bytes` to what the decoder may read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        self.0.get_mut().feed(bytes);
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        self.0.get_mut().finish();
    }

    /// Whether bytes other than zeros came after the end of the last member.
    pub(super) fn has_rest(&self) -> bool {
        self.0.get_ref().peek().iter().any(|byte| *byte != 0)
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    pub(super) fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            let count = self.0.read(out)?;
            if count > 0 {
                return Ok(count);
            }
            // A member ended. Zeros after it only fill up a block of a file.
            let input = self.0.get_mut();
            match input.peek().first() {
                None if !input.is_ended() => return Err(io::ErrorKind::WouldBlock.into()),
                None | Some(0) => return Ok(0),
                Some(_) => {
                    let rest = mem::replace(input, Input::new());
                    self.0 = GzDecoder::new(rest);
                }
            }
        }
    }
}
