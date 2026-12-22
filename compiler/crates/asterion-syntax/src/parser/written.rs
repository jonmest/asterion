//! Code as it is written, for messages that show the same code in another form.

use asterion_span::TextRange;

use super::{Parser, Spacing};
use crate::SyntaxKind;
use crate::kind::TokenSet;

/// How long code can be that a message repeats.
const MAX_SHOWN: usize = 80;

/// What an expression without operators and keywords consists of, outside of its brackets.
const SIMPLE: TokenSet = TokenSet::new(&[
    SyntaxKind::LowerIdent,
    SyntaxKind::UpperIdent,
    SyntaxKind::Integer,
    SyntaxKind::Float,
    SyntaxKind::Dot,
    SyntaxKind::SelfKw,
    SyntaxKind::TrueKw,
    SyntaxKind::FalseKw,
]);

/// Tokens of the text: those from `start` until before `end`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Part {
    pub(crate) start: usize,
    pub(crate) end: usize,
}

impl Parser<'_> {
    /// What was read from the token `start` on.
    pub(crate) fn part_from(&self, start: usize) -> Part {
        Part {
            start,
            end: self.position,
        }
    }

    pub(super) fn range_of(&self, part: Part) -> TextRange {
        let first = self.input.range(part.start);
        if part.end <= part.start {
            return TextRange::empty(first.start());
        }
        first.cover(self.input.range(part.end - 1))
    }

    /// The code of a part, if it is short enough for a message and on one line.
    pub(crate) fn shown(&self, part: Part) -> Option<&str> {
        let text = self.input.slice(self.range_of(part));
        let is_short = text.len() <= MAX_SHOWN && !text.contains('\n');
        (is_short && !text.is_empty()).then_some(text)
    }

    /// Whether a part needs no parentheses before `.` or after `!`. The part is short.
    pub(super) fn is_simple(&self, part: Part) -> bool {
        let mut depth = 0_usize;
        (part.start..part.end).all(|position| {
            let kind = self.input.get(position).kind;
            if matches!(kind, SyntaxKind::RParen | SyntaxKind::RBracket) {
                depth = depth.saturating_sub(1);
                return true;
            }
            let is_inside = depth > 0;
            if matches!(kind, SyntaxKind::LParen | SyntaxKind::LBracket) {
                depth += 1;
                return true;
            }
            is_inside || SIMPLE.contains(kind)
        })
    }

    /// The part inside of the parentheses, if one pair is around all of it.
    pub(super) fn without_parentheses(&self, part: Part) -> Part {
        let mut depth = 0_usize;
        for position in part.start..part.end {
            let kind = self.input.get(position).kind;
            if kind == SyntaxKind::LParen {
                depth += 1;
            } else if kind == SyntaxKind::RParen {
                depth = depth.saturating_sub(1);
            }
            let is_tuple = depth == 1 && kind == SyntaxKind::Comma;
            if is_tuple || depth == 0 && position + 1 < part.end {
                return part;
            }
        }
        let is_pair = depth == 0 && self.input.get(part.start).kind == SyntaxKind::LParen;
        if !is_pair || part.end < part.start + 3 {
            return part;
        }
        Part {
            start: part.start + 1,
            end: part.end - 1,
        }
    }

    /// Whether the token `ahead` places ahead follows the one before it without a space.
    pub(super) fn is_joined(&self, ahead: usize) -> bool {
        self.spacing(ahead) == Spacing::Joined
    }
}
