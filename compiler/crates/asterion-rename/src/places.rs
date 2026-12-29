//! Code that is a part of another file, such as a block of a document or a text in a test.

use std::ops::Range;

/// A text with the place in the file of each of its bytes.
#[derive(Debug, Clone, Default)]
pub(crate) struct Piece {
    pub(crate) code: String,
    /// The place of each byte. `None` for what is not in the file, such as the line before an
    /// example.
    places: Vec<Option<usize>>,
    /// Whether it is between quotes, where a new text needs a `\` before some letters.
    is_quoted: bool,
}

impl Piece {
    /// The start of a text between quotes.
    pub(crate) fn quoted() -> Self {
        Self {
            is_quoted: true,
            ..Self::default()
        }
    }

    /// Adds a part of a file.
    pub(crate) fn copy(&mut self, file: &str, range: Range<usize>) {
        self.code
            .push_str(file.get(range.clone()).unwrap_or_default());
        self.places.extend(range.map(Some));
    }

    /// Adds a text that is not in the file.
    pub(crate) fn put(&mut self, text: &str) {
        self.code.push_str(text);
        self.places.extend(text.bytes().map(|_| None));
    }

    /// Adds a letter that the file writes in another way.
    pub(crate) fn letter(&mut self, letter: char, at: usize) {
        self.code.push(letter);
        self.places.extend((0..letter.len_utf8()).map(|_| Some(at)));
    }

    /// A piece of the code of another piece, with the places in the file of that one.
    pub(crate) fn within(mut self, other: &Self) -> Self {
        for place in &mut self.places {
            *place = place.and_then(|place| other.places.get(place).copied().flatten());
        }
        self.is_quoted = other.is_quoted;
        self
    }

    /// The place in the file of a place in the code.
    pub(crate) fn place(&self, at: usize) -> Option<usize> {
        if let Some(place) = self.places.get(at).copied().flatten() {
            return Some(place);
        }
        // The end of the code, or of a line of it.
        let before = self.places.get(at.checked_sub(1)?).copied().flatten();
        before.map(|place| place + 1)
    }

    /// A text as it is written in the file.
    pub(crate) fn written(&self, text: &str) -> String {
        if self.is_quoted {
            text.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
        } else {
            text.to_owned()
        }
    }
}
