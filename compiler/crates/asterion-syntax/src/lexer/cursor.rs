//! A position in a text that moves forward.

use asterion_span::TextSize;

#[derive(Debug, Clone, Copy)]
pub(super) struct Cursor<'text> {
    rest: &'text str,
    position: TextSize,
}

impl<'text> Cursor<'text> {
    pub(super) fn new(text: &'text str) -> Self {
        Self {
            rest: text,
            position: TextSize::new(0),
        }
    }

    /// The text that has not been read.
    pub(super) fn rest(&self) -> &'text str {
        self.rest
    }

    pub(super) fn position(&self) -> TextSize {
        self.position
    }

    pub(super) fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    /// Reads one character.
    pub(super) fn next(&mut self) -> Option<char> {
        let next = self.peek()?;
        self.advance(next.len_utf8());
        Some(next)
    }

    /// Reads `text` if it comes next.
    pub(super) fn eat(&mut self, text: &str) -> bool {
        let found = self.rest.starts_with(text);
        if found {
            self.advance(text.len());
        }
        found
    }

    /// Reads while `condition` holds and returns what was read.
    pub(super) fn eat_while(&mut self, condition: impl Fn(char) -> bool) -> &'text str {
        let end = self.rest.find(|c| !condition(c)).unwrap_or(self.rest.len());
        self.advance(end)
    }

    /// Moves by a number of bytes that is known to end between two characters.
    fn advance(&mut self, bytes: usize) -> &'text str {
        let (read, rest) = self.rest.split_at_checked(bytes).unwrap_or((self.rest, ""));
        self.rest = rest;
        self.position += TextSize::of(read);
        read
    }
}
