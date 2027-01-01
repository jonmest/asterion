//! The bytes that wait for a decoder.

use std::io::{self, BufRead, Read};

/// The bytes that a decoder may read, which returns `WouldBlock` while more have not come yet.
pub(crate) struct Input {
    data: Vec<u8>,
    start: usize,
    ended: bool,
}

impl Input {
    /// A reader with no bytes yet.
    pub(crate) fn new() -> Input {
        Input {
            data: Vec::new(),
            start: 0,
            ended: false,
        }
    }

    /// Adds `bytes` after the bytes not read yet, and lets go of those that were read once most of
    /// the buffer is behind the start.
    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        if self.start > 0 && self.start.saturating_mul(2) >= self.data.len() {
            self.data.drain(..self.start);
            self.start = 0;
        }
        self.data.extend_from_slice(bytes);
    }

    /// The bytes not read yet.
    pub(crate) fn peek(&self) -> &[u8] {
        self.data.get(self.start..).unwrap_or(&[])
    }

    /// Says that no more bytes will come.
    pub(crate) fn finish(&mut self) {
        self.ended = true;
    }

    /// Whether no more bytes will come.
    pub(crate) fn is_ended(&self) -> bool {
        self.ended
    }

    /// Leaves out the next `amount` bytes.
    pub(crate) fn skip(&mut self, amount: usize) {
        self.start = self.start.saturating_add(amount).min(self.data.len());
        if self.start == self.data.len() {
            self.data.clear();
            self.start = 0;
        }
    }
}

impl Read for Input {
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

impl BufRead for Input {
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

#[cfg(test)]
mod tests {
    use super::Input;

    // [PRG-16]
    #[test]
    fn bytes_that_were_read_are_let_go() {
        let mut input = Input::new();
        for _ in 0..100 {
            input.feed(&[1; 10]);
            input.skip(input.peek().len() - 1);
        }
        assert_eq!(input.peek(), [1]);
        assert!(input.data.len() < 20);
    }

    // [PRG-16]
    #[test]
    fn a_feed_does_not_move_the_bytes_that_were_not_read_yet() {
        let mut input = Input::new();
        input.feed(&[7; 100]);
        input.skip(1);
        input.feed(&[8; 10]);
        assert_eq!(input.start, 1);
        assert_eq!(input.data.len(), 110);
        input.skip(55);
        input.feed(&[9; 4]);
        assert_eq!(input.start, 0);
        assert_eq!(input.peek().len(), 4 + 110 - 56);
    }
}
