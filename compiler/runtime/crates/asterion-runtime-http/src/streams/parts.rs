//! Pieces of a body that are read together.

use std::mem;

use hyper::body::Bytes;

/// What a read of a body gave: one part, or several parts of a request that wanted many at once.
pub(super) enum Part {
    One(Bytes),
    Many(Vec<Bytes>),
}

/// How many bytes of the body of a request a program reads at once in parts. If it wants more, it wants the whole body.
pub(super) const PART: usize = 64 * 1024;

/// Parts of a body that wait for the rest of it. They are put together once, in the array of the program.
#[derive(Default)]
pub(super) struct Parts {
    /// The first part, which is mostly all. It is kept aside, so that a body that comes in one part needs no vector.
    first: Option<Bytes>,
    /// Later parts as they came. Each of them keeps the memory that the connection read it into.
    whole: Vec<Bytes>,
    /// Bytes of small parts that came after those.
    small: Vec<u8>,
    pub(super) length: usize,
}

impl Parts {
    /// A part that is smaller is copied, unless it is the first one, which is mostly all: otherwise a client that sends
    /// byte by byte would have the server keep many times what it sends.
    const LARGE: usize = 16 * 1024;

    pub(super) fn add(&mut self, part: Bytes) {
        if part.is_empty() {
            return;
        }
        if self.first.is_none() {
            self.length = part.len();
            self.first = Some(part);
            return;
        }
        self.length += part.len();
        if part.len() >= Parts::LARGE {
            self.end_small();
            self.whole.push(part);
        } else {
            self.small.extend_from_slice(&part);
        }
    }

    pub(super) fn end_small(&mut self) {
        if !self.small.is_empty() {
            self.whole.push(Bytes::from(mem::take(&mut self.small)));
        }
    }

    #[cfg(test)]
    pub(super) fn all(mut self) -> Vec<Bytes> {
        self.end_small();
        let mut all = Vec::with_capacity(self.whole.len() + usize::from(self.first.is_some()));
        if let Some(first) = self.first {
            all.push(first);
        }
        all.extend(self.whole);
        all
    }

    /// The parts, as one part when there is only one, without a vector for it.
    pub(super) fn into_part(mut self) -> Part {
        self.end_small();
        let first = self.first.take();
        if self.whole.is_empty() {
            return Part::One(first.unwrap_or_default());
        }
        let mut all = Vec::with_capacity(self.whole.len() + usize::from(first.is_some()));
        if let Some(first) = first {
            all.push(first);
        }
        all.extend(self.whole);
        Part::Many(all)
    }
}
