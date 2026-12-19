//! Source files and positions in them.

use std::ops::Index;

use text_size::{TextRange, TextSize};

use crate::{Arena, ArenaIndex};

/// A file in [`SourceFiles`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileId(ArenaIndex<SourceFile>);

/// A range of text in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Span {
    /// The file.
    pub file: FileId,
    /// The range, in bytes.
    pub range: TextRange,
}

/// A position as people count it: both numbers start at 1, and columns count characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineColumn {
    /// The line.
    pub line: usize,
    /// The column.
    pub column: usize,
}

/// The path and text of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    path: String,
    text: String,
}

impl SourceFile {
    /// The path as it is shown to users.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The whole text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The line and column of a byte offset. Offsets outside the text or inside a character give
    /// the position of the text before them.
    #[must_use]
    pub fn line_column(&self, offset: TextSize) -> LineColumn {
        let offset = usize::from(offset).min(self.text.len());
        let before = &self.text.as_bytes().get(..offset).unwrap_or_default();
        let before = String::from_utf8_lossy(before);
        let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
        LineColumn {
            line: before.matches('\n').count() + 1,
            column: before
                .get(line_start..)
                .map_or(0, |line| line.chars().count())
                + 1,
        }
    }

    /// The text of a line without its line break, or nothing if there is no such line.
    #[must_use]
    pub fn line(&self, number: usize) -> &str {
        number
            .checked_sub(1)
            .and_then(|index| self.text.lines().nth(index))
            .unwrap_or_default()
    }
}

/// The files of a program.
#[derive(Debug, Clone, Default)]
pub struct SourceFiles {
    files: Arena<SourceFile>,
}

impl SourceFiles {
    /// Adds a file.
    pub fn add(&mut self, path: impl Into<String>, text: impl Into<String>) -> FileId {
        FileId(self.files.alloc(SourceFile {
            path: path.into(),
            text: text.into(),
        }))
    }

    /// All files, in the order in which they were added.
    pub fn iter(&self) -> impl Iterator<Item = (FileId, &SourceFile)> {
        self.files.iter().map(|(index, file)| (FileId(index), file))
    }
}

impl Index<FileId> for SourceFiles {
    type Output = SourceFile;

    fn index(&self, file: FileId) -> &SourceFile {
        &self.files[file.0]
    }
}

#[cfg(test)]
mod tests {
    use super::{LineColumn, SourceFiles};

    #[test]
    fn columns_count_characters() {
        let mut files = SourceFiles::default();
        let file = files.add("main.ast", "let å = 1\nlet b = å\n");
        let source = &files[file];
        let position = |offset: u32| {
            let LineColumn { line, column } = source.line_column(offset.into());
            (line, column)
        };
        assert_eq!(position(0), (1, 1));
        assert_eq!(position(6), (1, 6)); // `å` takes two bytes
        assert_eq!(position(11), (2, 1));
        assert_eq!(position(9999), (3, 1));
        assert_eq!(source.line(2), "let b = å");
        assert_eq!(source.line(0), "");
        assert_eq!(source.line(9), "");
    }
}
