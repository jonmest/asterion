//! The body of an answer, decoded as its parts arrive.

use std::io::{self, BufRead, Read};
use std::mem;

use http_body_util::BodyExt;
use hyper::body::{Body as _, Bytes, Frame, Incoming};

use super::codings::{Decoder, Encoding};
use crate::problems::{self, HttpProblem};

/// How large the buffer of one read from a decoder is.
pub(super) const BUFFER: usize = 32 * 1024;

/// How much may come after the end of a decoded body before the client stops reading.
const MOST_AFTER_THE_END: usize = 64 * 1024;

/// The body of an answer of the client, decoded if its `content-encoding` says so.
pub(crate) enum AnswerBody {
    /// The body as it came.
    Plain(Incoming),
    /// The body as its decoder gives it.
    Decoded(Box<Decoded>),
}

impl AnswerBody {
    /// The body of `body`, decoded according to `encodings`, in the order that they were applied.
    pub(crate) fn new(body: Incoming, encodings: Vec<Encoding>) -> AnswerBody {
        if encodings.is_empty() {
            AnswerBody::Plain(body)
        } else {
            AnswerBody::Decoded(Box::new(Decoded::new(body, encodings)))
        }
    }

    /// Whether nothing more of the body comes. A body that was decoded says so only when it was read
    /// to its end.
    pub(crate) fn is_whole(&self) -> bool {
        match self {
            AnswerBody::Plain(body) => body.is_end_stream(),
            AnswerBody::Decoded(_) => false,
        }
    }

    /// The next part of the body, or why it could not be read.
    pub(crate) async fn frame(&mut self) -> Option<Result<Frame<Bytes>, HttpProblem>> {
        match self {
            AnswerBody::Plain(body) => match body.frame().await {
                None => None,
                Some(Ok(frame)) => Some(Ok(frame)),
                Some(Err(error)) => Some(Err(problems::of_body(&error))),
            },
            AnswerBody::Decoded(decoded) => decoded.frame().await,
        }
    }
}

/// The bytes that a decoder may read, which returns `WouldBlock` while more have not come yet.
pub(super) struct Available {
    data: Vec<u8>,
    start: usize,
    ended: bool,
}

impl Available {
    /// A reader with no bytes yet.
    pub(super) fn new() -> Available {
        Available {
            data: Vec::new(),
            start: 0,
            ended: false,
        }
    }

    /// Adds `bytes` after the bytes not read yet, and lets go of those that were read.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        self.data.drain(..self.start);
        self.start = 0;
        self.data.extend_from_slice(bytes);
    }

    /// The bytes not read yet.
    pub(super) fn peek(&self) -> &[u8] {
        self.data.get(self.start..).unwrap_or(&[])
    }

    /// Says that no more bytes will come.
    pub(super) fn finish(&mut self) {
        self.ended = true;
    }

    /// Whether no more bytes will come.
    pub(super) fn is_ended(&self) -> bool {
        self.ended
    }

    /// Leaves out the next `amount` bytes.
    pub(super) fn skip(&mut self, amount: usize) {
        self.start = self.start.saturating_add(amount).min(self.data.len());
        if self.start == self.data.len() {
            self.data.clear();
            self.start = 0;
        }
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
        self.skip(amount);
    }
}

/// A body that is decoded as it arrives.
pub(crate) struct Decoded {
    inner: Incoming,
    encodings: Vec<Encoding>,
    /// Made when the first bytes come.
    decoder: Option<Decoder>,
    scratch: Vec<u8>,
    draining: bool,
    /// How many bytes after the end of the decoded body may still come.
    left: usize,
}

impl Decoded {
    /// The body `inner` decoded according to `encodings`.
    fn new(inner: Incoming, encodings: Vec<Encoding>) -> Decoded {
        Decoded {
            inner,
            encodings,
            decoder: None,
            scratch: Vec::new(),
            draining: false,
            left: MOST_AFTER_THE_END,
        }
    }

    /// The next decoded part of the body, or why it could not be read.
    async fn frame(&mut self) -> Option<Result<Frame<Bytes>, HttpProblem>> {
        loop {
            if self.draining {
                return self.drain().await;
            }
            let Some(decoder) = &mut self.decoder else {
                match self.first().await? {
                    Ok(()) => continue,
                    Err(problem) => return Some(Err(problem)),
                }
            };
            match decoder.read(&mut self.scratch) {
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

    /// Reads the first part of the answer of the server, and makes the decoder for it. A body
    /// without bytes, as of an answer to `HEAD`, has nothing to decode.
    async fn first(&mut self) -> Option<Result<(), HttpProblem>> {
        let frame = match self.inner.frame().await? {
            Ok(frame) => frame,
            Err(error) => return Some(Err(problems::of_body(&error))),
        };
        if let Some(data) = frame.into_data().ok().filter(|data| !data.is_empty()) {
            let mut decoder = Decoder::new(mem::take(&mut self.encodings));
            decoder.feed(&data);
            self.decoder = Some(decoder);
            self.scratch = vec![0; BUFFER];
        }
        Some(Ok(()))
    }

    /// Reads the next part of the answer of the server into the decoder.
    async fn pull(&mut self) -> Result<(), HttpProblem> {
        match self.inner.frame().await {
            None => {
                if let Some(decoder) = &mut self.decoder {
                    decoder.finish();
                }
                Ok(())
            }
            Some(Ok(frame)) => {
                if let (Some(decoder), Ok(data)) = (&mut self.decoder, frame.into_data()) {
                    decoder.feed(&data);
                }
                Ok(())
            }
            Some(Err(error)) => {
                self.end_stream();
                Err(problems::of_body(&error))
            }
        }
    }

    /// Ends the decoder, and lets the rest of the answer go.
    fn end_stream(&mut self) {
        self.decoder = None;
        self.draining = true;
    }

    /// Lets the rest of the answer go, so that its connection can be kept. An answer that goes on
    /// for long ends here, and its connection is closed when the program closes the stream.
    async fn drain(&mut self) -> Option<Result<Frame<Bytes>, HttpProblem>> {
        loop {
            match self.inner.frame().await {
                None => return None,
                Some(Ok(frame)) => {
                    let length = frame.data_ref().map_or(0, Bytes::len);
                    self.left = self.left.checked_sub(length)?;
                }
                Some(Err(error)) => return Some(Err(problems::of_body(&error))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Available;

    // [PRG-16]
    #[test]
    fn bytes_that_were_read_are_let_go() {
        let mut input = Available::new();
        for _ in 0..100 {
            input.feed(&[1; 10]);
            input.skip(input.peek().len() - 1);
        }
        assert_eq!(input.peek(), [1]);
        assert!(input.data.len() < 20);
    }
}
