//! Places in a text: the compiler counts bytes, and the protocol counts lines and, in a line,
//! UTF-16 code units, or bytes if the editor agrees to that.

use asterion_span::{SourceFile, TextRange, TextSize};

/// What the column of a position counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Encoding {
    /// Bytes of UTF-8, which the compiler counts as well.
    Utf8,
    /// Code units of UTF-16, which the protocol counts unless the editor offers something else.
    Utf16,
}

impl Encoding {
    /// The name of the encoding in the protocol.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Utf8 => "utf-8",
            Self::Utf16 => "utf-16",
        }
    }

    fn width(self, character: char) -> u32 {
        let width = match self {
            Self::Utf8 => character.len_utf8(),
            Self::Utf16 => character.len_utf16(),
        };
        u32::try_from(width).unwrap_or(1)
    }
}

/// A place as the protocol writes it, counted from zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Position {
    pub(crate) line: u32,
    pub(crate) character: u32,
}

/// A range as the protocol writes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Range {
    pub(crate) start: Position,
    pub(crate) end: Position,
}

/// A text whose offsets become positions.
pub(crate) trait Lines {
    fn text(&self) -> &str;

    /// The line of an offset, counted from zero, and where it starts.
    fn line_start(&self, offset: usize) -> (usize, usize);
}

/// Counts the lines each time, so this is for a few positions.
impl Lines for str {
    fn text(&self) -> &str {
        self
    }

    fn line_start(&self, offset: usize) -> (usize, usize) {
        let before = self.get(..offset).unwrap_or_default();
        let start = before.rfind('\n').map_or(0, |newline| newline + 1);
        (before.matches('\n').count(), start)
    }
}

/// Knows where its lines start, so this is for every name of a file.
impl Lines for SourceFile {
    fn text(&self) -> &str {
        SourceFile::text(self)
    }

    fn line_start(&self, offset: usize) -> (usize, usize) {
        SourceFile::line_start(self, offset)
    }
}

/// The byte offset of a position. A line after the last one is the end of the text, and a column
/// after the end of its line is the end of the line, as the protocol says.
pub(crate) fn offset(text: &str, position: Position, encoding: Encoding) -> TextSize {
    let mut start = 0;
    for _ in 0..position.line {
        match text.get(start..).and_then(|rest| rest.find('\n')) {
            Some(newline) => start += newline + 1,
            None => return size(text.len()),
        }
    }
    let line = text.get(start..).unwrap_or_default();
    let line = line.split('\n').next().unwrap_or_default();
    let line = line.strip_suffix('\r').unwrap_or(line);
    let mut counted = 0;
    let mut bytes = 0;
    for character in line.chars() {
        if counted >= position.character {
            break;
        }
        counted += encoding.width(character);
        bytes += character.len_utf8();
    }
    size(start + bytes)
}

/// The position of a byte offset. An offset inside a character is the start of that character.
pub(crate) fn position(
    lines: &(impl Lines + ?Sized),
    offset: TextSize,
    encoding: Encoding,
) -> Position {
    let text = lines.text();
    let mut offset = usize::from(offset).min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let (line, start) = lines.line_start(offset);
    let column = text.get(start..offset).unwrap_or_default();
    let character = column
        .chars()
        .map(|character| encoding.width(character))
        .sum();
    Position {
        line: u32::try_from(line).unwrap_or(u32::MAX),
        character,
    }
}

/// The range of a byte range.
pub(crate) fn range(lines: &(impl Lines + ?Sized), range: TextRange, encoding: Encoding) -> Range {
    Range {
        start: position(lines, range.start(), encoding),
        end: position(lines, range.end(), encoding),
    }
}

/// The byte range of a range.
pub(crate) fn text_range(text: &str, range: Range, encoding: Encoding) -> TextRange {
    let start = offset(text, range.start, encoding);
    let end = offset(text, range.end, encoding).max(start);
    TextRange::new(start, end)
}

fn size(offset: usize) -> TextSize {
    TextSize::try_from(offset).unwrap_or(TextSize::from(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::{Encoding, Position, offset, position};

    // `é` takes two bytes and one unit of UTF-16, and `𝄞` four bytes and two units.
    const TEXT: &str = "let a = 1\nlet é𝄞 = \"x\"\r\nend";

    fn at(line: u32, character: u32) -> Position {
        Position { line, character }
    }

    #[test]
    fn columns_count_units_of_the_encoding() {
        let equals = TEXT.find(" = \"").unwrap();
        let utf16 = at(1, 7);
        let utf8 = at(1, 10);
        assert_eq!(usize::from(offset(TEXT, utf16, Encoding::Utf16)), equals);
        assert_eq!(usize::from(offset(TEXT, utf8, Encoding::Utf8)), equals);
        assert_eq!(
            position(TEXT, offset(TEXT, utf16, Encoding::Utf16), Encoding::Utf16),
            utf16
        );
        assert_eq!(
            position(TEXT, offset(TEXT, utf8, Encoding::Utf8), Encoding::Utf8),
            utf8
        );
    }

    #[test]
    fn places_outside_the_text_are_its_edges() {
        let end_of_second = TEXT.find("\r\n").unwrap();
        assert_eq!(
            usize::from(offset(TEXT, at(1, 99), Encoding::Utf16)),
            end_of_second
        );
        assert_eq!(
            usize::from(offset(TEXT, at(9, 0), Encoding::Utf16)),
            TEXT.len()
        );
        assert_eq!(position(TEXT, 9999.into(), Encoding::Utf16), at(2, 3));
        // Inside `é`, which is the start of `é`.
        let inside = u32::try_from(TEXT.find('é').unwrap() + 1).unwrap();
        assert_eq!(position(TEXT, inside.into(), Encoding::Utf16), at(1, 4));
    }
}
