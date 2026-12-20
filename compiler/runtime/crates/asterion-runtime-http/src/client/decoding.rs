//! Decoding of answers whose header `content-encoding` is `gzip` or `deflate`, as `fetch` of
//! Node decodes them (PRG-16). The body is decoded as its parts arrive, so that it is never all
//! in memory at once.

use std::io::{self, BufRead, Read};
use std::mem;

use flate2::bufread::{DeflateDecoder, GzDecoder, ZlibDecoder};
use http_body_util::BodyExt;
use hyper::Response;
use hyper::body::{Bytes, Frame, Incoming};
use hyper::header::CONTENT_ENCODING;

use crate::problems::{self, HttpProblem};

/// How large the buffer of one read from a decoder is.
const BUFFER: usize = 32 * 1024;

/// How the body of an answer is encoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Encoding {
    /// No encoding, or one that the client does not decode.
    Plain,
    /// `gzip`, or `x-gzip`.
    Gzip,
    /// `deflate`: a zlib stream, or raw deflate as some servers send it.
    Deflate,
}

/// The encoding of the body of `response`, from its header `content-encoding`.
pub(super) fn encoding_of(response: &Response<Incoming>) -> Encoding {
    let value = response
        .headers()
        .get(CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .map(str::trim);
    let Some(value) = value else {
        return Encoding::Plain;
    };
    if value.eq_ignore_ascii_case("gzip") || value.eq_ignore_ascii_case("x-gzip") {
        return Encoding::Gzip;
    }
    if value.eq_ignore_ascii_case("deflate") {
        return Encoding::Deflate;
    }
    Encoding::Plain
}

/// The body of an answer of the client, decoded if its `content-encoding` says so.
pub(crate) enum AnswerBody {
    /// The body as it came.
    Plain(Incoming),
    /// The body as its decoder gives it.
    Decoded(Box<Decoded>),
}

impl AnswerBody {
    /// The body of `body`, decoded according to `encoding`.
    pub(super) fn new(body: Incoming, encoding: Encoding) -> AnswerBody {
        match encoding {
            Encoding::Plain => AnswerBody::Plain(body),
            Encoding::Gzip | Encoding::Deflate => {
                AnswerBody::Decoded(Box::new(Decoded::new(body, encoding)))
            }
        }
    }

    /// The next part of the body, or why it could not be read.
    pub(crate) async fn frame(&mut self) -> Option<Result<Frame<Bytes>, HttpProblem>> {
        match self {
            AnswerBody::Plain(body) => match body.frame().await {
                None => None,
                Some(Ok(frame)) => Some(Ok(frame)),
                Some(Err(error)) => Some(Err(problems::of_hyper(&error))),
            },
            AnswerBody::Decoded(decoded) => decoded.frame().await,
        }
    }
}

/// The bytes that a decoder may read, which returns `WouldBlock` while more have not come yet.
struct Available {
    data: Vec<u8>,
    start: usize,
    ended: bool,
}

impl Available {
    /// A reader with no bytes yet.
    fn new() -> Available {
        Available {
            data: Vec::new(),
            start: 0,
            ended: false,
        }
    }

    /// Adds `bytes` after the bytes not read yet.
    fn feed(&mut self, bytes: &[u8]) {
        if self.start == self.data.len() {
            self.data.clear();
            self.start = 0;
        }
        self.data.extend_from_slice(bytes);
    }

    /// The bytes not read yet.
    fn peek(&self) -> &[u8] {
        self.data.get(self.start..).unwrap_or(&[])
    }

    /// Says that no more bytes will come.
    fn finish(&mut self) {
        self.ended = true;
    }
}

impl Read for Available {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let available = self.fill_buf()?;
        let count = available.len().min(into.len());
        let Some(some) = available.get(..count) else {
            return Ok(0);
        };
        let Some(target) = into.get_mut(..count) else {
            return Ok(0);
        };
        target.copy_from_slice(some);
        self.consume(count);
        Ok(count)
    }
}

impl BufRead for Available {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.start < self.data.len() {
            return Ok(self.peek());
        }
        if self.ended {
            return Ok(&[]);
        }
        Err(io::Error::from(io::ErrorKind::WouldBlock))
    }

    fn consume(&mut self, amount: usize) {
        self.start = self.start.saturating_add(amount).min(self.data.len());
        if self.start == self.data.len() {
            self.data.clear();
            self.start = 0;
        }
    }
}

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
enum Deflate {
    /// Waiting for the first two bytes, which say which kind it is.
    Starting(Available),
    /// A stream with a zlib header.
    Zlib(ZlibDecoder<Available>),
    /// A raw deflate stream.
    Raw(DeflateDecoder<Available>),
    /// The stream ended.
    Ended,
}

impl Deflate {
    /// Adds `bytes` to what the decoder may read.
    fn feed(&mut self, bytes: &[u8]) {
        match self {
            Deflate::Starting(input) => input.feed(bytes),
            Deflate::Zlib(decoder) => decoder.get_mut().feed(bytes),
            Deflate::Raw(decoder) => decoder.get_mut().feed(bytes),
            Deflate::Ended => {}
        }
    }

    /// Says that no more bytes will come.
    fn finish(&mut self) {
        match self {
            Deflate::Starting(input) => input.finish(),
            Deflate::Zlib(decoder) => decoder.get_mut().finish(),
            Deflate::Raw(decoder) => decoder.get_mut().finish(),
            Deflate::Ended => {}
        }
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Deflate::Starting(input) => {
                if input.peek().len() < 2 && !input.ended {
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

/// The decoder of a body.
enum Decoder {
    /// A gzip stream.
    Gzip(GzDecoder<Available>),
    /// A deflate stream.
    Deflate(Deflate),
    /// The stream ended.
    Ended,
}

impl Decoder {
    /// A decoder for `encoding`.
    fn new(encoding: Encoding) -> Decoder {
        match encoding {
            Encoding::Gzip => Decoder::Gzip(GzDecoder::new(Available::new())),
            Encoding::Deflate => Decoder::Deflate(Deflate::Starting(Available::new())),
            Encoding::Plain => Decoder::Ended,
        }
    }

    /// Adds `bytes` to what the decoder may read.
    fn feed(&mut self, bytes: &[u8]) {
        match self {
            Decoder::Gzip(decoder) => decoder.get_mut().feed(bytes),
            Decoder::Deflate(decoder) => decoder.feed(bytes),
            Decoder::Ended => {}
        }
    }

    /// Says that no more bytes will come.
    fn finish(&mut self) {
        match self {
            Decoder::Gzip(decoder) => decoder.get_mut().finish(),
            Decoder::Deflate(decoder) => decoder.finish(),
            Decoder::Ended => {}
        }
    }

    /// Reads the next bytes, or `WouldBlock` if more must come first.
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        match self {
            Decoder::Gzip(decoder) => decoder.read(out),
            Decoder::Deflate(decoder) => decoder.read(out),
            Decoder::Ended => Ok(0),
        }
    }
}

/// A body that is decoded as it arrives.
pub(crate) struct Decoded {
    inner: Incoming,
    decoder: Decoder,
    scratch: Vec<u8>,
    draining: bool,
}

impl Decoded {
    /// The body `inner` decoded according to `encoding`.
    fn new(inner: Incoming, encoding: Encoding) -> Decoded {
        Decoded {
            inner,
            decoder: Decoder::new(encoding),
            scratch: vec![0; BUFFER],
            draining: false,
        }
    }

    /// The next decoded part of the body, or why it could not be read.
    async fn frame(&mut self) -> Option<Result<Frame<Bytes>, HttpProblem>> {
        loop {
            if self.draining {
                return self.drain().await;
            }
            match self.decoder.read(&mut self.scratch) {
                Ok(0) => self.end_stream(),
                Ok(count) => {
                    let bytes = Bytes::copy_from_slice(self.scratch.get(..count).unwrap_or(&[]));
                    return Some(Ok(Frame::data(bytes)));
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    match self.pull().await {
                        Ok(()) => {}
                        Err(problem) => return Some(Err(problem)),
                    }
                }
                Err(error) => {
                    self.end_stream();
                    let message = format!("no answer came ({error})");
                    return Some(Err(HttpProblem::NoAnswer(message)));
                }
            }
        }
    }

    /// Reads the next part of the answer of the server into the decoder.
    async fn pull(&mut self) -> Result<(), HttpProblem> {
        match self.inner.frame().await {
            None => {
                self.decoder.finish();
                Ok(())
            }
            Some(Ok(frame)) => {
                if let Ok(data) = frame.into_data() {
                    self.decoder.feed(&data);
                }
                Ok(())
            }
            Some(Err(error)) => {
                self.end_stream();
                Err(problems::of_hyper(&error))
            }
        }
    }

    /// Ends the decoder, and lets the rest of the answer go.
    fn end_stream(&mut self) {
        self.decoder = Decoder::Ended;
        self.draining = true;
    }

    /// Lets the rest of the answer go, so that its connection can be kept.
    async fn drain(&mut self) -> Option<Result<Frame<Bytes>, HttpProblem>> {
        loop {
            match self.inner.frame().await {
                None => return None,
                Some(Ok(_)) => {}
                Some(Err(error)) => return Some(Err(problems::of_hyper(&error))),
            }
        }
    }
}
