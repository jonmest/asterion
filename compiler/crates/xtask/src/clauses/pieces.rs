//! Code in files and in documentation.

use std::ops::Range;
use std::path::Path;

use asterion_syntax::{Entry, SyntaxNode};

use crate::files::TextFile;

/// Code in a file: all of it, or a block in its documentation.
pub(super) struct Piece {
    pub(super) entry: Entry,
    pub(super) range: Range<usize>,
    /// What each line begins with.
    pub(super) margin: String,
    pub(super) code: String,
    pub(super) first_line: usize,
}

impl Piece {
    pub(super) fn parsed(&self) -> SyntaxNode {
        asterion_syntax::parse_as(self.entry, &self.code).syntax()
    }

    pub(super) fn written(&self, code: &str) -> String {
        if self.margin.is_empty() {
            return code.to_owned();
        }
        let lines = code.lines().map(|line| {
            let line = format!("{}{line}", self.margin);
            line.trim_end().to_owned() + "\n"
        });
        lines.collect()
    }
}

pub(super) fn is_code(path: &str) -> bool {
    has_end(path, "ast")
}

pub(super) fn has_end(path: &str, end: &str) -> bool {
    Path::new(path)
        .extension()
        .is_some_and(|found| found == end)
}

/// The code of a file of code.
pub(super) fn whole(file: &TextFile) -> Option<Piece> {
    is_code(&file.path).then(|| Piece {
        entry: Entry::File,
        range: 0..file.text.len(),
        margin: String::new(),
        code: file.text.clone(),
        first_line: 1,
    })
}

/// The blocks of code in documentation.
pub(super) fn blocks(path: &str, text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let is_code = is_code(path);
    let mut at = 0;
    let mut open: Option<Piece> = None;
    for (number, line) in text.split_inclusive('\n').enumerate() {
        let start = at;
        at += line.len();
        let trimmed = line.trim_start().trim_start_matches("///").trim();
        if let Some(mut piece) = open.take() {
            if trimmed == "```" {
                piece.range.end = start;
                pieces.push(piece);
                continue;
            }
            let bare = line.strip_prefix(&piece.margin);
            piece.code.push_str(bare.unwrap_or("\n"));
            open = Some(piece);
        } else if trimmed == "```ml" && (!is_code || line.trim_start().starts_with("///")) {
            let margin = line.split("```").next().unwrap_or_default();
            open = Some(Piece {
                entry: Entry::Fragment,
                range: at..at,
                margin: margin.to_owned(),
                code: String::new(),
                first_line: number + 2,
            });
        }
    }
    pieces
}
