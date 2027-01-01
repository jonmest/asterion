//! Encoders that take their bytes in parts.

use std::io::{self, Write};
use std::mem;

use brotli::CompressorWriter;
use flate2::Compression;
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use ruzstd::encoding::{CompressionLevel, compress_to_vec};

use crate::decoding::Encoding;

/// The buffer between the encoder of brotli and what it writes to.
const BROTLI_BUFFER: usize = 4096;

/// The window of brotli, 4 MiB: more memory than that would be needed to read it again.
const BROTLI_WINDOW: u32 = 22;

/// How many bytes become a frame of zstd of their own. The encoder of `ruzstd` wants all bytes of a
/// frame at once, and looks back only 128 KiB, so frames of this size lose almost nothing.
const FRAME: usize = 1024 * 1024;

/// How much work an encoder takes to make bytes smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Level {
    /// The least.
    Fast,
    /// What most programs take.
    Usual,
    /// The most.
    Small,
}

/// An encoder and what it wrote and nobody took yet.
pub(crate) enum Encoder {
    /// gzip.
    Gzip(GzEncoder<Vec<u8>>),
    /// zlib.
    Zlib(ZlibEncoder<Vec<u8>>),
    /// deflate without a header.
    Deflate(DeflateEncoder<Vec<u8>>),
    /// brotli, whose encoder is large.
    Brotli(Box<CompressorWriter<Vec<u8>>>),
    /// zstd.
    Zstd(Zstd),
    /// The bytes have ended.
    Ended(Vec<u8>),
}

/// The encoder of zstd: frames one after another.
pub(crate) struct Zstd {
    waiting: Vec<u8>,
    written: Vec<u8>,
    has_frame: bool,
}

impl Zstd {
    /// Makes a frame of the bytes that wait.
    fn frame(&mut self) {
        let frame = compress_to_vec(self.waiting.as_slice(), CompressionLevel::Fastest);
        self.written.extend_from_slice(&frame);
        self.waiting.clear();
        self.has_frame = true;
    }
}

impl Encoder {
    /// An encoder without bytes. zstd has one level, which is a fast one.
    pub(crate) fn new(encoding: Encoding, level: Level) -> Encoder {
        let compression = match level {
            Level::Fast => Compression::fast(),
            Level::Usual => Compression::default(),
            Level::Small => Compression::best(),
        };
        let quality = match level {
            Level::Fast => 1,
            Level::Usual => 5,
            Level::Small => 11,
        };
        match encoding {
            Encoding::Gzip => Encoder::Gzip(GzEncoder::new(Vec::new(), compression)),
            Encoding::Zlib | Encoding::ZlibOrDeflate => {
                Encoder::Zlib(ZlibEncoder::new(Vec::new(), compression))
            }
            Encoding::Deflate => Encoder::Deflate(DeflateEncoder::new(Vec::new(), compression)),
            Encoding::Brotli => Encoder::Brotli(Box::new(CompressorWriter::new(
                Vec::new(),
                BROTLI_BUFFER,
                quality,
                BROTLI_WINDOW,
            ))),
            Encoding::Zstd => Encoder::Zstd(Zstd {
                waiting: Vec::new(),
                written: Vec::new(),
                has_frame: false,
            }),
        }
    }

    /// Adds more bytes.
    pub(crate) fn add(&mut self, bytes: &[u8]) -> io::Result<()> {
        match self {
            Encoder::Gzip(encoder) => encoder.write_all(bytes),
            Encoder::Zlib(encoder) => encoder.write_all(bytes),
            Encoder::Deflate(encoder) => encoder.write_all(bytes),
            Encoder::Brotli(encoder) => encoder.write_all(bytes),
            Encoder::Zstd(encoder) => {
                encoder.waiting.extend_from_slice(bytes);
                if encoder.waiting.len() >= FRAME {
                    encoder.frame();
                }
                Ok(())
            }
            Encoder::Ended(_) => Ok(()),
        }
    }

    /// Says that no more bytes will come.
    pub(crate) fn finish(&mut self) -> io::Result<()> {
        let encoder = mem::replace(self, Encoder::Ended(Vec::new()));
        let rest = match encoder {
            Encoder::Gzip(encoder) => encoder.finish()?,
            Encoder::Zlib(encoder) => encoder.finish()?,
            Encoder::Deflate(encoder) => encoder.finish()?,
            Encoder::Brotli(encoder) => encoder.into_inner(),
            Encoder::Zstd(mut encoder) => {
                if !encoder.has_frame || !encoder.waiting.is_empty() {
                    encoder.frame();
                }
                encoder.written
            }
            Encoder::Ended(rest) => rest,
        };
        *self = Encoder::Ended(rest);
        Ok(())
    }

    /// What was written since the last time.
    pub(crate) fn take(&mut self) -> Vec<u8> {
        mem::take(match self {
            Encoder::Gzip(encoder) => encoder.get_mut(),
            Encoder::Zlib(encoder) => encoder.get_mut(),
            Encoder::Deflate(encoder) => encoder.get_mut(),
            Encoder::Brotli(encoder) => encoder.get_mut(),
            Encoder::Zstd(encoder) => &mut encoder.written,
            Encoder::Ended(rest) => rest,
        })
    }

    /// Gives back a buffer that `take` gave, so that the next output uses its room again.
    pub(crate) fn give_back(&mut self, mut buffer: Vec<u8>) {
        buffer.clear();
        let target = match self {
            Encoder::Gzip(encoder) => encoder.get_mut(),
            Encoder::Zlib(encoder) => encoder.get_mut(),
            Encoder::Deflate(encoder) => encoder.get_mut(),
            Encoder::Brotli(encoder) => encoder.get_mut(),
            Encoder::Zstd(encoder) => &mut encoder.written,
            Encoder::Ended(rest) => rest,
        };
        if buffer.capacity() > target.capacity() {
            *target = buffer;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Encoder, Level};
    use crate::decoding::{Decoder, Encoding};

    const ALL: [Encoding; 5] = [
        Encoding::Gzip,
        Encoding::Zlib,
        Encoding::Deflate,
        Encoding::Brotli,
        Encoding::Zstd,
    ];

    /// Bytes that look random or repeat, as `kind` says, the same each time.
    fn sample(length: usize, kind: u64) -> Vec<u8> {
        let mut state = kind + 1;
        (0..length)
            .map(|position| {
                state = state
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1);
                let random = (state >> 33).to_le_bytes()[0];
                match kind % 4 {
                    0 => random,
                    1 => random % 4 + b'a',
                    2 => b"tea and cake, ".get(position % 14).copied().unwrap_or(0),
                    _ => u8::from(random > 250),
                }
            })
            .collect()
    }

    fn packed(encoding: Encoding, level: Level, bytes: &[u8], part: usize) -> Vec<u8> {
        let mut encoder = Encoder::new(encoding, level);
        let mut out = Vec::new();
        for part in bytes.chunks(part) {
            encoder.add(part).unwrap();
            out.extend(encoder.take());
        }
        encoder.finish().unwrap();
        out.extend(encoder.take());
        out
    }

    fn unpacked(encoding: Encoding, bytes: &[u8]) -> Vec<u8> {
        let mut decoder = Decoder::new(vec![encoding]);
        decoder.feed(bytes);
        decoder.finish();
        let mut out = Vec::new();
        let mut buffer = vec![0; 32 * 1024];
        loop {
            match decoder.read(&mut buffer).unwrap() {
                0 => return out,
                count => out.extend_from_slice(&buffer[..count]),
            }
        }
    }

    // [PRG-73]
    #[test]
    fn what_is_packed_comes_back_the_same() {
        for encoding in ALL {
            for level in [Level::Fast, Level::Usual, Level::Small] {
                for (kind, length) in [
                    (0, 0),
                    (0, 1),
                    (0, 40_000),
                    (1, 131_073),
                    (2, 5000),
                    (3, 9000),
                ] {
                    let bytes = sample(length, kind);
                    let small = packed(encoding, level, &bytes, 9999);
                    assert_eq!(unpacked(encoding, &small), bytes, "{encoding:?} {length}");
                }
            }
        }
    }

    // [PRG-73]
    #[test]
    fn many_bytes_of_zstd_are_several_frames() {
        let bytes = sample(1_100_000, 1);
        let small = packed(Encoding::Zstd, Level::Usual, &bytes, 70_000);
        assert!(small.len() < bytes.len() / 2);
        assert_eq!(unpacked(Encoding::Zstd, &small), bytes);
    }
}
