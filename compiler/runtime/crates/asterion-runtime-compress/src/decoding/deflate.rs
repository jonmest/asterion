//! A decoder of deflate, whose stream begins with a zlib header or with raw deflate.

use std::io::{self, Read};
use std::mem;

use flate2::bufread::{DeflateDecoder, ZlibDecoder};

use crate::input::Input;

/// Whether `bytes` start with a zlib header, as `deflate` sends with one.
fn is_zlib_header(bytes: &[u8]) -> bool {
    let (Some(&cmf), Some(&flg)) = (bytes.first(), bytes.get(1)) else {
        return false;
    };
    let method = cmf & 0x0f;
    let window = cmf >> 4;
    let check = u16::from(cmf) * 256 + u16::from(flg);
    method == 8 && window <= 7 && check % 31 == 0
}

/// A deflate decoder whose stream begins with a zlib header or with raw deflate.
pub(super) enum Deflate {
    /// Waiting for the first two bytes, which say which kind it is.
    Starting(Input),
    /// A stream with a zlib header.
    Zlib(ZlibDecoder<Input>),
    /// A raw deflate stream.
    Raw(DeflateDecoder<Input>),
    /// The stream ended.
    Ended,
}

impl Deflate {
    /// A decoder with no bytes yet, which takes both kinds.
    pub(super) fn either() -> Deflate {
        Deflate::Starting(Input::new())
    }

    /// A decoder with no bytes yet, which wants a zlib header.
    pub(super) fn zlib() -> Deflate {
        Deflate::Zlib(ZlibDecoder::new(Input::new()))
    }

    /// A decoder with no bytes yet, which wants raw deflate.
    pub(super) fn raw() -> Deflate {
        Deflate::Raw(DeflateDecoder::new(Input::new()))
    }

    /// Whether bytes came after the end of the stream.
    pub(super) fn has_rest(&self) -> bool {
        match self {
            Deflate::Starting(input) => !input.peek().is_empty(),
            Deflate::Zlib(decoder) => !decoder.get_ref().peek().is_empty(),
            Deflate::Raw(decoder) => !decoder.get_ref().peek().is_empty(),
            Deflate::Ended => false,
        }
    }

    /// Adds `bytes` to what the decoder may read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        match self {
            Deflate::Starting(input) => input.feed(bytes),
            Deflate::Zlib(decoder) => decoder.get_mut().feed(bytes),
            Deflate::Raw(decoder) => decoder.get_mut().feed(bytes),
            Deflate::Ended => {}
        }
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        match self {
            Deflate::Starting(input) => input.finish(),
            Deflate::Zlib(decoder) => decoder.get_mut().finish(),
            Deflate::Raw(decoder) => decoder.get_mut().finish(),
            Deflate::Ended => {}
        }
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    pub(super) fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Deflate::Starting(input) => {
                if input.peek().len() < 2 && !input.is_ended() {
                    return Err(io::Error::from(io::ErrorKind::WouldBlock));
                }
                let zlib = is_zlib_header(input.peek());
                let Deflate::Starting(input) = mem::replace(self, Deflate::Ended) else {
                    return Ok(0);
                };
                let mut decoder = if zlib {
                    Deflate::Zlib(ZlibDecoder::new(input))
                } else {
                    Deflate::Raw(DeflateDecoder::new(input))
                };
                let result = decoder.read(out);
                *self = decoder;
                result
            }
            Deflate::Zlib(decoder) => decoder.read(out),
            Deflate::Raw(decoder) => decoder.read(out),
            Deflate::Ended => Ok(0),
        }
    }
}
