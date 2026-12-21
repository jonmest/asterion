//! Which encodings an answer has, and the chain of decoders that undoes them.

use std::io::{self, Read};

use flate2::bufread::GzDecoder;
use hyper::Response;
use hyper::body::Incoming;
use hyper::header::CONTENT_ENCODING;

use super::body::{Available, BUFFER};
#[cfg(feature = "compression")]
use super::brotli::Brotli;
use super::deflate::Deflate;
#[cfg(feature = "compression")]
use super::zstd::Zstd;

/// How the body of an answer is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    /// `gzip`, or `x-gzip`.
    Gzip,
    /// `deflate`: a zlib stream, or raw deflate as some servers send it.
    Deflate,
    /// `br`: brotli.
    #[cfg(feature = "compression")]
    Brotli,
    /// `zstd`: zstd.
    #[cfg(feature = "compression")]
    Zstd,
}

/// The encodings of the body of `response`, in the order that its header names them, or none if
/// the header names one that the client does not decode.
pub(crate) fn encodings_of(response: &Response<Incoming>) -> Vec<Encoding> {
    let mut encodings = Vec::new();
    for value in response.headers().get_all(CONTENT_ENCODING) {
        let Ok(text) = value.to_str() else {
            return Vec::new();
        };
        for token in text.split(',') {
            let token = token.trim();
            if token.is_empty() {
                continue;
            }
            let Some(coding) = coding_of(token) else {
                return Vec::new();
            };
            encodings.push(coding);
        }
    }
    encodings
}

/// The encoding that `token` names, if the client decodes it.
fn coding_of(token: &str) -> Option<Encoding> {
    if token.eq_ignore_ascii_case("gzip") || token.eq_ignore_ascii_case("x-gzip") {
        return Some(Encoding::Gzip);
    }
    if token.eq_ignore_ascii_case("deflate") {
        return Some(Encoding::Deflate);
    }
    #[cfg(feature = "compression")]
    {
        if token.eq_ignore_ascii_case("br") {
            return Some(Encoding::Brotli);
        }
        if token.eq_ignore_ascii_case("zstd") {
            return Some(Encoding::Zstd);
        }
    }
    None
}

/// The decoders of a body, in the order in which the bytes pass through them.
pub(super) struct Decoder {
    stages: Vec<Stage>,
    scratch: Vec<u8>,
}

impl Decoder {
    /// A decoder for `encodings`, in the order that the header named them.
    pub(super) fn new(encodings: Vec<Encoding>) -> Decoder {
        let stages = encodings.into_iter().rev().map(Stage::new).collect();
        Decoder {
            stages,
            scratch: vec![0; BUFFER],
        }
    }

    /// Adds `bytes` to what the first decoder may read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        if let Some(stage) = self.stages.first_mut() {
            stage.feed(bytes);
        }
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        if let Some(stage) = self.stages.first_mut() {
            stage.finish();
        }
    }

    /// Ends the decoder.
    pub(super) fn end(&mut self) {
        self.stages.clear();
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    pub(super) fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let Some(last) = self.stages.len().checked_sub(1) else {
            return Ok(0);
        };
        loop {
            let result = match self.stages.get_mut(last) {
                Some(stage) => stage.read(out),
                None => return Ok(0),
            };
            match result {
                Ok(count) => return Ok(count),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if last == 0 {
                        return Err(error);
                    }
                    self.pump(last)?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    /// Moves decoded bytes from the decoders before `target` into the input of `target`.
    fn pump(&mut self, target: usize) -> io::Result<()> {
        let Decoder { stages, scratch } = self;
        let mut current = target.saturating_sub(1);
        loop {
            let result = match stages.get_mut(current) {
                Some(stage) => stage.read(scratch),
                None => return Ok(()),
            };
            match result {
                Ok(0) => {
                    if let Some(next) = stages.get_mut(current + 1) {
                        next.finish();
                    }
                    if current + 1 >= target {
                        return Ok(());
                    }
                    current += 1;
                }
                Ok(count) => {
                    if let Some(next) = stages.get_mut(current + 1) {
                        next.feed(scratch.get(..count).unwrap_or(&[]));
                    }
                    if current + 1 >= target {
                        return Ok(());
                    }
                    current += 1;
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if current == 0 {
                        return Err(error);
                    }
                    current -= 1;
                }
                Err(error) => return Err(error),
            }
        }
    }
}

/// One decoder in the chain.
enum Stage {
    /// A gzip stream.
    Gzip(Box<GzDecoder<Available>>),
    /// A deflate stream.
    Deflate(Box<Deflate>),
    /// A brotli stream.
    #[cfg(feature = "compression")]
    Brotli(Box<Brotli>),
    /// A zstd stream.
    #[cfg(feature = "compression")]
    Zstd(Box<Zstd>),
}

impl Stage {
    /// A decoder for `encoding`.
    fn new(encoding: Encoding) -> Stage {
        match encoding {
            Encoding::Gzip => Stage::Gzip(Box::new(GzDecoder::new(Available::new()))),
            Encoding::Deflate => Stage::Deflate(Box::new(Deflate::new())),
            #[cfg(feature = "compression")]
            Encoding::Brotli => Stage::Brotli(Box::new(Brotli::new())),
            #[cfg(feature = "compression")]
            Encoding::Zstd => Stage::Zstd(Box::new(Zstd::new())),
        }
    }

    /// Adds `bytes` to what the decoder may read.
    fn feed(&mut self, bytes: &[u8]) {
        match self {
            Stage::Gzip(decoder) => decoder.get_mut().feed(bytes),
            Stage::Deflate(decoder) => decoder.feed(bytes),
            #[cfg(feature = "compression")]
            Stage::Brotli(decoder) => decoder.feed(bytes),
            #[cfg(feature = "compression")]
            Stage::Zstd(decoder) => decoder.feed(bytes),
        }
    }

    /// Says that no more bytes will come.
    fn finish(&mut self) {
        match self {
            Stage::Gzip(decoder) => decoder.get_mut().finish(),
            Stage::Deflate(decoder) => decoder.finish(),
            #[cfg(feature = "compression")]
            Stage::Brotli(decoder) => decoder.finish(),
            #[cfg(feature = "compression")]
            Stage::Zstd(decoder) => decoder.finish(),
        }
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Stage::Gzip(decoder) => decoder.read(out),
            Stage::Deflate(decoder) => decoder.read(out),
            #[cfg(feature = "compression")]
            Stage::Brotli(decoder) => decoder.read(out),
            #[cfg(feature = "compression")]
            Stage::Zstd(decoder) => decoder.read(out),
        }
    }
}

#[cfg(all(test, feature = "compression"))]
mod tests {
    use std::io;

    use super::{Decoder, Encoding};

    /// Decodes `bytes` one byte at a time, as parts of an answer arrive.
    fn decode(encodings: Vec<Encoding>, bytes: &[u8]) -> io::Result<Vec<u8>> {
        let mut decoder = Decoder::new(encodings);
        let mut out = [0; 64];
        let mut output = Vec::new();
        let mut fed = 0;
        let mut finished = false;
        loop {
            match decoder.read(&mut out) {
                Ok(0) => return Ok(output),
                Ok(count) => output.extend_from_slice(out.get(..count).unwrap_or(&[])),
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    if fed < bytes.len() {
                        let end = (fed + 1).min(bytes.len());
                        decoder.feed(bytes.get(fed..end).unwrap_or(&[]));
                        fed = end;
                    } else if finished {
                        return Err(error);
                    } else {
                        decoder.finish();
                        finished = true;
                    }
                }
                Err(error) => return Err(error),
            }
        }
    }

    // [PRG-16]
    #[test]
    fn stacked_encodings_are_undone_from_the_last_to_the_first() {
        let stacked = [
            40, 181, 47, 253, 32, 33, 9, 1, 0, 11, 14, 128, 120, 156, 147, 239, 230, 96, 0, 3, 230,
            211, 30, 103, 79, 158, 100, 103, 104, 91, 38, 96, 198, 10, 20, 0, 0, 71, 223, 5, 166,
            3,
        ];
        let encodings = vec![
            Encoding::Gzip,
            Encoding::Deflate,
            Encoding::Brotli,
            Encoding::Zstd,
        ];
        assert_eq!(decode(encodings, &stacked).unwrap(), b"hello");
    }

    // [PRG-16]
    #[test]
    fn broken_and_cut_off_answers_fail() {
        let cases = [
            (Encoding::Gzip, &b"hello"[..]),
            (
                Encoding::Gzip,
                &[
                    31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54,
                ][..],
            ),
            (Encoding::Deflate, &b"hello"[..]),
            (
                Encoding::Deflate,
                &[120, 156, 203, 72, 205, 201, 201, 7, 0][..],
            ),
            (Encoding::Brotli, &b"hello"[..]),
            (Encoding::Brotli, &[11, 2, 128, 104, 101][..]),
            (Encoding::Zstd, &b"hello"[..]),
            (
                Encoding::Zstd,
                &[40, 181, 47, 253, 32, 5, 41, 0, 0, 104][..],
            ),
        ];
        for (encoding, bytes) in cases {
            let error = decode(vec![encoding], bytes).unwrap_err();
            assert_ne!(error.kind(), io::ErrorKind::WouldBlock);
        }
    }
}
