//! Source files and positions in them.

use std::ops::Index;
use std::sync::{Arc, OnceLock};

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

/// The path and text of a file. A copy shares the text.
#[derive(Debug, Clone)]
pub struct SourceFile {
    inside: Arc<Inside>,
}

#[derive(Debug)]
struct Inside {
    path: String,
    text: String,
    /// Where each line starts, once somebody asks for a line. For most files of the standard library,
    /// nobody does.
    lines: OnceLock<Vec<usize>>,
}

/// Where the lines start is no difference, because it follows from the text.
impl PartialEq for SourceFile {
    fn eq(&self, other: &Self) -> bool {
        self.path() == other.path() && self.text() == other.text()
    }
}

impl Eq for SourceFile {}

impl SourceFile {
    /// The path as it is shown to users.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.inside.path
    }

    /// The whole text.
    #[must_use]
    pub fn text(&self) -> &str {
        &self.inside.text
    }

    /// Where each line starts.
    fn lines(&self) -> &[usize] {
        self.inside.lines.get_or_init(|| {
            let ends = self.text().match_indices('\n').map(|(end, _)| end + 1);
            [0].into_iter().chain(ends).collect()
        })
    }

    /// The line and column of a byte offset. Offsets outside the text or inside a character give
    /// the position of the text before them.
    #[must_use]
    pub fn line_column(&self, offset: TextSize) -> LineColumn {
        let offset = usize::from(offset).min(self.text().len());
        let (line, start) = self.line_start(offset);
        let before = self.text().as_bytes().get(start..offset);
        let before = String::from_utf8_lossy(before.unwrap_or_default());
        LineColumn {
            line: line + 1,
            column: before.chars().count() + 1,
        }
    }

    /// The line of a byte offset, counted from 0, and where it starts.
    #[must_use]
    pub fn line_start(&self, offset: usize) -> (usize, usize) {
        let line = self.lines().partition_point(|start| *start <= offset);
        let line = line.saturating_sub(1);
        (line, self.lines().get(line).copied().unwrap_or_default())
    }

    /// The text of a line without its line break, or nothing if there is no such line.
    #[must_use]
    pub fn line(&self, number: usize) -> &str {
        let start = number
            .checked_sub(1)
            .and_then(|index| self.lines().get(index));
        let rest = start.and_then(|start| self.text().get(*start..));
        rest.and_then(|rest| rest.lines().next())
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
            inside: Arc::new(Inside {
                path: path.into(),
                text: text.into(),
                lines: OnceLock::new(),
            }),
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
