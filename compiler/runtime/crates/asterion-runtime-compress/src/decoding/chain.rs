//! The forms of smaller bytes, and a chain of decoders for bytes with several of them.

use std::io;

#[cfg(feature = "full")]
use super::brotli::Brotli;
use super::deflate::Deflate;
use super::gzip::Gzip;
#[cfg(feature = "full")]
use super::zstd::Zstd;

/// How large the buffer between two decoders is.
const BUFFER: usize = 32 * 1024;

/// How bytes are made smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// gzip (RFC 1952).
    Gzip,
    /// zlib (RFC 1950).
    Zlib,
    /// deflate (RFC 1951), without a header.
    Deflate,
    /// The `deflate` of HTTP: a zlib stream, or deflate without a header as some servers send it.
    ZlibOrDeflate,
    /// brotli (RFC 7932).
    #[cfg(feature = "full")]
    Brotli,
    /// zstd (RFC 8878).
    #[cfg(feature = "full")]
    Zstd,
}

/// The decoders of bytes with one encoding or several, in the order in which the bytes pass through
/// them.
pub struct Decoder {
    stages: Vec<Stage>,
    scratch: Vec<u8>,
}

impl Decoder {
    /// A decoder for `encodings`, in the order that they were applied.
    #[must_use]
    pub fn new(encodings: Vec<Encoding>) -> Decoder {
        let stages = encodings.into_iter().rev().map(Stage::new).collect();
        Decoder {
            stages,
            scratch: vec![0; BUFFER],
        }
    }

    /// Adds `bytes` to what the first decoder may read.
    pub fn feed(&mut self, bytes: &[u8]) {
        if let Some(stage) = self.stages.first_mut() {
            stage.feed(bytes);
        }
    }

    /// Says that no more bytes will come.
    pub fn finish(&mut self) {
        if let Some(stage) = self.stages.first_mut() {
            stage.finish();
        }
    }

    /// Whether bytes that nothing needs came after the end of the encoded ones. Only for a decoder
    /// that has ended.
    #[must_use]
    pub fn has_rest(&mut self) -> bool {
        self.stages.first_mut().is_some_and(Stage::has_rest)
    }

    /// Reads the next bytes. None means that they have ended.
    ///
    /// # Errors
    ///
    /// `WouldBlock` if more must come first, and another error if the bytes are broken.
    pub fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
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
    Gzip(Box<Gzip>),
    /// A deflate stream.
    Deflate(Box<Deflate>),
    /// A brotli stream.
    #[cfg(feature = "full")]
    Brotli(Box<Brotli>),
    /// A zstd stream.
    #[cfg(feature = "full")]
    Zstd(Box<Zstd>),
}

impl Stage {
    /// A decoder for `encoding`.
    fn new(encoding: Encoding) -> Stage {
        match encoding {
            Encoding::Gzip => Stage::Gzip(Box::new(Gzip::new())),
            Encoding::Zlib => Stage::Deflate(Box::new(Deflate::zlib())),
            Encoding::Deflate => Stage::Deflate(Box::new(Deflate::raw())),
            Encoding::ZlibOrDeflate => Stage::Deflate(Box::new(Deflate::either())),
            #[cfg(feature = "full")]
            Encoding::Brotli => Stage::Brotli(Box::new(Brotli::new())),
            #[cfg(feature = "full")]
            Encoding::Zstd => Stage::Zstd(Box::new(Zstd::new())),
        }
    }

    /// Adds `bytes` to what the decoder may read.
    fn feed(&mut self, bytes: &[u8]) {
        match self {
            Stage::Gzip(decoder) => decoder.feed(bytes),
            Stage::Deflate(decoder) => decoder.feed(bytes),
            #[cfg(feature = "full")]
            Stage::Brotli(decoder) => decoder.feed(bytes),
            #[cfg(feature = "full")]
            Stage::Zstd(decoder) => decoder.feed(bytes),
        }
    }

    /// Says that no more bytes will come.
    fn finish(&mut self) {
        match self {
            Stage::Gzip(decoder) => decoder.finish(),
            Stage::Deflate(decoder) => decoder.finish(),
            #[cfg(feature = "full")]
            Stage::Brotli(decoder) => decoder.finish(),
            #[cfg(feature = "full")]
            Stage::Zstd(decoder) => decoder.finish(),
        }
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Stage::Gzip(decoder) => decoder.read(out),
            Stage::Deflate(decoder) => decoder.read(out),
            #[cfg(feature = "full")]
            Stage::Brotli(decoder) => decoder.read(out),
            #[cfg(feature = "full")]
            Stage::Zstd(decoder) => decoder.read(out),
        }
    }

    /// Whether bytes that nothing needs came after the end.
    fn has_rest(&mut self) -> bool {
        match self {
            Stage::Gzip(decoder) => decoder.has_rest(),
            Stage::Deflate(decoder) => decoder.has_rest(),
            #[cfg(feature = "full")]
            Stage::Brotli(decoder) => decoder.has_rest(),
            // It reads them as another frame.
            #[cfg(feature = "full")]
            Stage::Zstd(_) => false,
        }
    }
}

#[cfg(all(test, feature = "full"))]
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
            Encoding::ZlibOrDeflate,
            Encoding::Brotli,
            Encoding::Zstd,
        ];
        assert_eq!(decode(encodings, &stacked).unwrap(), b"hello");
    }

    /// The error of a body that asks for a window before it has any content.
    fn refused(encoding: Encoding, bytes: &[u8]) -> String {
        let decoded = decode(vec![encoding], bytes);
        decoded
            .err()
            .map_or_else(String::new, |error| error.to_string())
    }

    // [PRG-16]
    #[test]
    fn a_body_that_needs_a_large_window_is_refused() {
        // Frames of zstd without content that ask for 8 MiB, for the next larger window, and for
        // 64 MiB.
        let window = |byte| [40, 181, 47, 253, 0, byte, 1, 0, 0];
        assert_eq!(decode(vec![Encoding::Zstd], &window(0x68)).unwrap(), b"");
        for byte in [0x69, 0x80] {
            let error = refused(Encoding::Zstd, &window(byte));
            assert!(error.contains("window"), "{error}");
        }
        // `hello` in brotli with a window of 1 GiB.
        let large = [17, 30, 8, 0, 2, 104, 101, 108, 108, 111, 3];
        let error = refused(Encoding::Brotli, &large);
        assert_eq!(error, "Invalid Data");
    }

    /// `hello` in gzip and in zstd.
    const GZIP: [u8; 25] = [
        31, 139, 8, 0, 0, 0, 0, 0, 0, 3, 203, 72, 205, 201, 201, 7, 0, 134, 166, 16, 54, 5, 0, 0, 0,
    ];
    const ZSTD: [u8; 14] = [40, 181, 47, 253, 32, 5, 41, 0, 0, 104, 101, 108, 108, 111];

    // [PRG-16]
    #[test]
    fn parts_one_after_another_are_one_body() {
        let gzip = [&GZIP[..], &GZIP].concat();
        assert_eq!(decode(vec![Encoding::Gzip], &gzip).unwrap(), b"hellohello");
        let filled = [&gzip[..], &[0; 9]].concat();
        assert_eq!(
            decode(vec![Encoding::Gzip], &filled).unwrap(),
            b"hellohello"
        );
        // A frame of zstd that decoders leave out, before, between, and after the others.
        let left_out = [0x50, 0x2a, 0x4d, 0x18, 3, 0, 0, 0, 1, 2, 3];
        let zstd = [&left_out[..], &ZSTD, &left_out, &ZSTD, &ZSTD, &left_out].concat();
        assert_eq!(
            decode(vec![Encoding::Zstd], &zstd).unwrap(),
            b"hellohellohello"
        );
    }

    // [PRG-73]
    #[test]
    fn a_length_that_does_not_fit_is_a_broken_body() {
        let mut longer = ZSTD;
        longer[5] = 6;
        let error = refused(Encoding::Zstd, &longer);
        assert_eq!(
            error,
            "the length at the start is not the number of bytes that came"
        );
    }

    // [PRG-16]
    #[test]
    fn something_else_after_a_part_is_a_broken_body() {
        for (encoding, part) in [(Encoding::Gzip, &GZIP[..]), (Encoding::Zstd, &ZSTD)] {
            for rest in [&b"junk"[..], part.get(..7).unwrap()] {
                assert!(decode(vec![encoding], &[part, rest].concat()).is_err());
            }
        }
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
            (Encoding::ZlibOrDeflate, &b"hello"[..]),
            (
                Encoding::ZlibOrDeflate,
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
