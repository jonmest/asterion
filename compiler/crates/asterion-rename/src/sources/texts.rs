//! The programs in test data, and texts that are only statements.

use asterion_syntax::Entry;

use crate::places::Piece;
use crate::sources::parts::Parts;

/// The line that stands between the programs in a file of cases.
const BETWEEN: &str = "\n----\n";

/// The programs in a file of cases, with a line `----` between them.
pub(crate) fn of_cases(text: &str) -> Vec<Piece> {
    let mut pieces = Vec::new();
    let mut at = 0;
    for case in text.split(BETWEEN) {
        let mut piece = Piece::default();
        piece.copy(text, at..at + case.len());
        pieces.push(piece);
        at += case.len() + BETWEEN.len();
    }
    pieces
}

/// A text of a test, which can be a module, or only statements.
pub(crate) fn as_module(piece: Piece) -> Piece {
    if asterion_syntax::parse(&piece.code).errors().is_empty() {
        return piece;
    }
    let as_lines = asterion_syntax::parse_as(Entry::Fragment, &piece.code);
    if !as_lines.errors().is_empty() {
        return piece;
    }
    let mut at = 0;
    let lines = piece.code.split_inclusive('\n').map(|line| {
        let start = at;
        at += line.len();
        start..at
    });
    let mut parts = Parts::default();
    parts.add(&piece.code, &lines.collect::<Vec<_>>());
    parts.piece(&piece.code).within(&piece)
}
