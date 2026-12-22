//! A zstd decoder whose input arrives in parts.

use std::fmt::Display;
use std::io::{self, Read};

use ruzstd::decoding::FrameDecoder;

use super::body::Available;

/// The largest window that a body may need, which is memory that the decoder takes at once: what
/// RFC 9659 allows on the web.
const MOST: u64 = 8 * 1024 * 1024;

/// The decoder of a zstd stream.
pub(super) struct Zstd {
    decoder: FrameDecoder,
    input: Available,
    state: State,
}

/// How far the decoder has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// The frame header has not been read yet.
    Waiting,
    /// The frame header was read.
    Ready,
    /// The frame ended.
    Ended,
}

impl Zstd {
    /// A decoder with no bytes yet.
    pub(super) fn new() -> Zstd {
        let mut decoder = FrameDecoder::new();
        decoder.set_max_window_size(MOST);
        Zstd {
            decoder,
            input: Available::new(),
            state: State::Waiting,
        }
    }

    /// Adds `bytes` to what the decoder may read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        self.input.feed(bytes);
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        self.input.finish();
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    pub(super) fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        loop {
            match self.state {
                State::Ended => return Ok(0),
                State::Waiting => {
                    if !self.start()? {
                        return Err(would_block());
                    }
                    self.state = State::Ready;
                }
                State::Ready => {}
            }
            if self.decoder.can_collect() > 0 {
                return self.decoder.read(out);
            }
            if self.decoder.is_finished() {
                self.state = State::Ended;
                return Ok(0);
            }
            let available = self.input.peek();
            if available.is_empty() {
                return self.more();
            }
            let (read, written) = match self.decoder.decode_from_to(available, out) {
                Ok(pair) => pair,
                Err(error) => return Err(invalid(&error)),
            };
            if read > available.len() {
                return self.more();
            }
            self.input.skip(read);
            if written > 0 {
                return Ok(written);
            }
            if read == 0 {
                return self.more();
            }
        }
    }

    /// Why no output came: more bytes must come first, or the stream is broken.
    fn more(&self) -> io::Result<usize> {
        if self.input.is_ended() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected end of zstd stream",
            ));
        }
        Err(would_block())
    }

    /// Reads the frame header once enough bytes have come, and says whether it did.
    fn start(&mut self) -> io::Result<bool> {
        let (result, consumed, waiting) = {
            let mut header = HeaderReader::new(&self.input);
            let result = self.decoder.init(&mut header);
            (result, header.consumed, header.blocked)
        };
        match result {
            Ok(()) => {
                self.input.skip(consumed);
                Ok(true)
            }
            Err(_) if waiting => Ok(false),
            Err(error) => Err(invalid(&error)),
        }
    }
}

/// A reader of the frame header that does not consume the bytes until the header is whole.
struct HeaderReader<'input> {
    input: &'input Available,
    consumed: usize,
    blocked: bool,
}

impl<'input> HeaderReader<'input> {
    /// A reader over the bytes not read from `input` yet.
    fn new(input: &'input Available) -> HeaderReader<'input> {
        HeaderReader {
            input,
            consumed: 0,
            blocked: false,
        }
    }
}

impl Read for HeaderReader<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if out.is_empty() {
            return Ok(0);
        }
        let available = self.input.peek();
        let remaining = available.get(self.consumed..).unwrap_or(&[]);
        if remaining.is_empty() {
            if self.input.is_ended() {
                return Ok(0);
            }
            self.blocked = true;
            return Err(would_block());
        }
        let count = remaining.len().min(out.len());
        let Some(source) = remaining.get(..count) else {
            return Ok(0);
        };
        let Some(target) = out.get_mut(..count) else {
            return Ok(0);
        };
        target.copy_from_slice(source);
        self.consumed += count;
        Ok(count)
    }
}

/// A `WouldBlock` error, which says that more bytes must come first.
fn would_block() -> io::Error {
    io::Error::from(io::ErrorKind::WouldBlock)
}

/// A broken zstd stream.
fn invalid(error: &impl Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}
