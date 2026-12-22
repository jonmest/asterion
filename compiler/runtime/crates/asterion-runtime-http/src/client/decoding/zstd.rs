//! A zstd decoder whose input arrives in parts.

use std::fmt::Display;
use std::io::{self, Read};

use ruzstd::decoding::FrameDecoder;
use ruzstd::decoding::errors::{FrameDecoderError, ReadFrameHeaderError};

use super::body::Available;

/// The largest window that a body may need, which is memory that the decoder takes at once: what
/// RFC 9659 allows on the web.
const MOST: u64 = 8 * 1024 * 1024;

/// The decoder of a zstd stream, which has one frame or several one after another.
pub(super) struct Zstd {
    decoder: FrameDecoder,
    input: Available,
    state: State,
}

/// How far the decoder has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// No frame has begun yet.
    Waiting,
    /// The header of a frame was read.
    Ready,
    /// A frame ended. The stream may end here, or have another one.
    Between,
    /// A frame that decoders leave out has this many bytes more.
    LeavingOut(usize),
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
                State::Between if self.input.peek().is_empty() => {
                    return if self.input.is_ended() {
                        Ok(0)
                    } else {
                        Err(would_block())
                    };
                }
                State::Waiting | State::Between => {
                    self.start()?;
                    continue;
                }
                State::LeavingOut(0) => {
                    self.state = State::Between;
                    continue;
                }
                State::LeavingOut(left) => {
                    let count = left.min(self.input.peek().len());
                    if count == 0 {
                        return self.more();
                    }
                    self.input.skip(count);
                    self.state = State::LeavingOut(left - count);
                    continue;
                }
                State::Ready => {}
            }
            if self.decoder.can_collect() > 0 {
                return self.decoder.read(out);
            }
            if self.decoder.is_finished() {
                self.state = State::Between;
                continue;
            }
            let available = one_block(self.input.peek());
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

    /// Reads the header of a frame, or `WouldBlock` if it has not come whole.
    fn start(&mut self) -> io::Result<()> {
        let (result, consumed, waiting) = {
            let mut header = HeaderReader::new(&self.input);
            let result = self.decoder.init(&mut header);
            (result, header.consumed, header.blocked)
        };
        match result {
            Ok(()) => self.state = State::Ready,
            Err(_) if waiting => return Err(would_block()),
            Err(FrameDecoderError::ReadFrameHeaderError(ReadFrameHeaderError::SkipFrame {
                length,
                ..
            })) => self.state = State::LeavingOut(usize::try_from(length).unwrap_or(usize::MAX)),
            Err(error) => return Err(invalid(&error)),
        }
        self.input.skip(consumed);
        Ok(())
    }
}

/// The beginning of `available` that has the next block of a frame and nothing after it that could
/// be another one, so that the decoder does not hold the content of many blocks at once: four bytes
/// can stand for 128 KB. After the last block, a checksum of four bytes may follow.
fn one_block(available: &[u8]) -> &[u8] {
    let Some(&[first, second, third]) = available.first_chunk() else {
        return available;
    };
    let head = u32::from_le_bytes([first, second, third, 0]);
    let content = if (head >> 1) & 3 == 1 { 1 } else { head >> 3 };
    let checksum = if head & 1 == 1 { 4 } else { 0 };
    let length = usize::try_from(3 + content + checksum).unwrap_or(usize::MAX);
    available.get(..length.max(4)).unwrap_or(available)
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

#[cfg(test)]
mod tests {
    use super::Zstd;

    // [PRG-16]
    #[test]
    fn a_read_decodes_only_what_it_needs() {
        // A frame of a thousand blocks, each of one byte that is repeated 128 KB.
        let mut bytes = vec![40, 181, 47, 253, 0, 0x38];
        for _ in 0..1000 {
            bytes.extend_from_slice(&[0x02, 0, 0x10, 7]);
        }
        let mut decoder = Zstd::new();
        decoder.feed(&bytes);
        let mut out = [0; 100];
        assert_eq!(decoder.read(&mut out).unwrap(), 100);
        assert_eq!(out, [7; 100]);
        assert!(decoder.input.peek().len() > 3900);
    }
}
