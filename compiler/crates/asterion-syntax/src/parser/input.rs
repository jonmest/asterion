//! The tokens as the parser sees them: without comments and whitespace.

use asterion_span::{TextRange, TextSize};

use crate::lexer::Token;
use crate::{SyntaxKind, lexer};

/// What is between a token and the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spacing {
    /// Nothing.
    Joined,
    /// Spaces or comments.
    SameLine,
    /// At least one line break.
    NewLine,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct InputToken {
    pub(super) kind: SyntaxKind,
    pub(super) spacing: Spacing,
    range: TextRange,
}

pub(super) struct Input<'text> {
    text: &'text str,
    tokens: Vec<InputToken>,
    pub(super) end: InputToken,
}

impl<'text> Input<'text> {
    pub(super) fn new(text: &'text str, all: &[Token]) -> Self {
        let mut tokens = Vec::with_capacity(all.len());
        let mut spacing = Spacing::NewLine;
        for &Token { kind, range } in all {
            if kind.is_trivia() {
                if lexer::slice(text, range).contains('\n') {
                    spacing = Spacing::NewLine;
                } else if spacing == Spacing::Joined {
                    spacing = Spacing::SameLine;
                }
            } else {
                tokens.push(InputToken {
                    kind,
                    spacing,
                    range,
                });
                spacing = Spacing::Joined;
            }
        }
        let end = InputToken {
            kind: SyntaxKind::EndOfFile,
            spacing: Spacing::NewLine,
            range: TextRange::empty(TextSize::of(text)),
        };
        Self { text, tokens, end }
    }

    /// The token at `position`. Behind the last one is the end of the file.
    pub(super) fn get(&self, position: usize) -> InputToken {
        self.tokens.get(position).copied().unwrap_or(self.end)
    }

    pub(super) fn text(&self, position: usize) -> &'text str {
        lexer::slice(self.text, self.get(position).range)
    }

    /// The code in `range`.
    pub(super) fn slice(&self, range: TextRange) -> &'text str {
        lexer::slice(self.text, range)
    }

    pub(super) fn range(&self, position: usize) -> TextRange {
        self.get(position).range
    }

    /// The space at the start of the line that has the position `at`.
    pub(super) fn indentation(&self, at: TextSize) -> &'text str {
        let before = self.slice(TextRange::up_to(at));
        let line = before.rsplit('\n').next().unwrap_or_default();
        let code = line.trim_start_matches([' ', '\t']);
        line.strip_suffix(code).unwrap_or_default()
    }

    /// The position right after the token before `position`. This is where to show that something
    /// is missing at the end of a line.
    pub(super) fn end_of_previous(&self, position: usize) -> TextRange {
        let previous = position.checked_sub(1);
        previous.map_or_else(TextRange::default, |previous| {
            TextRange::empty(self.range(previous).end())
        })
    }
}
