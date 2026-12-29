//! The examples in the comments of code (CMD-05).

use std::ops::Range;

use crate::places::Piece;
use crate::sources::parts::Parts;

/// How a line of a comment begins.
const COMMENT: &str = "///";

/// Each example, as a module of its own.
pub(crate) fn pieces(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut open: Option<Vec<Range<usize>>> = None;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at + (line.len() - line.trim_start().len());
        let code = line.trim_start().strip_prefix(COMMENT);
        let bare = code.map(str::trim);
        if bare.is_some_and(|bare| bare.starts_with("```")) {
            if let Some(lines) = open.take() {
                let mut parts = Parts::default();
                parts.add(text, &lines);
                pieces.push(parts.piece(text));
            } else if bare == Some("```ml") {
                open = Some(Vec::new());
            }
        } else if let (Some(lines), Some(code)) = (&mut open, code) {
            let space = usize::from(code.starts_with(' '));
            lines.push(start + COMMENT.len() + space..at + line.len());
        } else {
            open = None;
        }
        at += line.len();
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::pieces;

    // [CMD-05]
    #[test]
    fn an_example_is_a_module_of_its_own() {
        let text =
            "pub trait A {\n  /// About.\n  /// ```ml\n  /// one()\n  /// ```\n  fn a()\n}\n";
        let found = pieces(text);
        assert_eq!(found.len(), 1);
        let piece = found.first().unwrap();
        let before = "test \"example\" {\n";
        assert_eq!(piece.code, format!("{before}one()\n}}\n"));
        assert_eq!(piece.place(before.len()), text.find("one()"));
    }
}
