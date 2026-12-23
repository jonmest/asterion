//! Finds each `{` whose `}` is missing. The parser alone would notice it at the next declaration, or
//! at the end of the file. Where the `}` belongs is seen from the indentation (ARC-02).

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use super::state::MAX_NESTING;
use super::{Parser, Spacing};
use crate::kind::TokenSet;
use crate::{SyntaxError, SyntaxKind};

/// Code whose `}` is missing. Until [`Parser::leave_open_code`], the parser sees the end of the
/// file at `end`, so that everything that began in the code ends there.
#[derive(Debug, Clone, Copy)]
pub(super) struct OpenCode {
    /// The first `{` that is still open at `end`.
    start: usize,
    /// The declaration after the code, or the end of the file.
    pub(super) end: usize,
    /// The `{` that the indentation shows as the one without a `}`.
    brace: usize,
}

/// A `{` that was not closed yet.
#[derive(Debug, Clone, Copy)]
struct Brace {
    position: usize,
    /// How deep the line is that it is on.
    indentation: usize,
}

/// The `{` that are open while the tokens are read.
#[derive(Debug, Default)]
struct Braces {
    /// Those that the parser has open: each `}` closes the last one.
    open: Vec<Brace>,
    /// Those that are open if a `}` at the start of a line closes the one with its indentation.
    fitting: Vec<Brace>,
    /// The first one that was left out of `fitting` without a `}`.
    unclosed: Option<Brace>,
}

impl Braces {
    fn open(&mut self, brace: Brace) {
        self.open.push(brace);
        self.fitting.push(brace);
    }

    /// Reads a `}`, which has an indentation if it starts a line.
    fn close(&mut self, indentation: Option<usize>) {
        self.open.pop();
        if let Some(depth) = indentation {
            // Deeper code is refused, so there is no need to look further.
            let mut last = self.fitting.iter().rev().take(MAX_NESTING);
            if last.any(|brace| brace.indentation == depth) {
                self.leave_out(|brace| brace.indentation > depth);
            }
        }
        self.fitting.pop();
    }

    /// Leaves out the last ones that are `unclosed`.
    fn leave_out(&mut self, unclosed: impl Fn(Brace) -> bool) {
        while let Some(brace) = self.fitting.pop_if(|brace| unclosed(*brace)) {
            self.unclosed = self.unclosed.or(Some(brace));
        }
    }

    /// The code that ends without its `}` before the declaration at `end`.
    fn open_code(&mut self, end: usize) -> Option<OpenCode> {
        let unclosed = self.unclosed.take();
        let start = self.open.get(self.fitting.len())?.position;
        self.open.truncate(self.fitting.len());
        Some(OpenCode {
            start,
            end,
            brace: unclosed?.position,
        })
    }
}

impl Parser<'_> {
    /// Finds all code with a missing `}`, the last one first.
    pub(super) fn find_open_code(&mut self) {
        let unmatched = self.unmatched_braces();
        if unmatched.is_empty() {
            return;
        }
        let mut found = Vec::new();
        let mut braces = Braces::default();
        while !self.at_end() {
            let starts_line = self.spacing(0) == Spacing::NewLine;
            if self.at(SyntaxKind::LBrace) {
                braces.open(self.brace());
            } else if self.at(SyntaxKind::RBrace) {
                let depth = self.depth(self.position);
                braces.close(starts_line.then_some(depth));
            } else if self.at(SyntaxKind::ElseKw) && starts_line && !self.is_after_brace() {
                // The `}` of the `if` was before it, maybe with a space that is still there. After a
                // `let`, the line is deeper than the block.
                let depth = self.depth(self.position);
                braces.leave_out(|brace| brace.indentation + 1 >= depth);
            } else if self.at_declaration() {
                let depth = self.depth(self.position);
                braces.leave_out(|brace| {
                    let is_unmatched = unmatched.binary_search(&brace.position).is_ok();
                    brace.indentation >= depth && is_unmatched
                });
                found.extend(braces.open_code(self.position));
            } else if self.at(SyntaxKind::LetKw) && starts_line && braces.fitting.is_empty() {
                // A value outside of functions, if everything before it should be closed.
                found.extend(braces.open_code(self.position));
            }
            self.position += 1;
        }
        braces.leave_out(|_| true);
        found.extend(braces.open_code(self.position));
        found.reverse();
        self.position = 0;
        self.open_code = found;
    }

    /// The position of each `{` that has no `}`, if each `}` closes the last one that is open.
    fn unmatched_braces(&self) -> Vec<usize> {
        let mut open = Vec::new();
        let mut position = 0;
        loop {
            let kind = self.input.get(position).kind;
            if kind == SyntaxKind::LBrace {
                open.push(position);
            } else if kind == SyntaxKind::RBrace {
                open.pop();
            } else if kind == SyntaxKind::EndOfFile {
                return open;
            }
            position += 1;
        }
    }

    /// The current `{`. A header can go on over several lines, whose first one its `}` fits.
    fn brace(&self) -> Brace {
        const HEADER: TokenSet = TokenSet::new(&[
            SyntaxKind::AmpAmp,
            SyntaxKind::PipePipe,
            SyntaxKind::Arrow,
            SyntaxKind::DoesKw,
        ]);
        /// How many tokens a header has that is looked at.
        const MAX_TOKENS: usize = 200;
        // The value of a `let` with `else` can be on a line of its own.
        let is_else = self.previous_text() == "else";
        let mut start = self.position;
        for position in (0..=self.position).rev().take(MAX_TOKENS) {
            let token = self.input.get(position);
            if token.spacing == Spacing::NewLine {
                start = position;
                let before = self.input.get(position.saturating_sub(1)).kind;
                let is_value = is_else && before == SyntaxKind::Eq;
                if !HEADER.contains(token.kind) && !is_value {
                    break;
                }
            }
        }
        Brace {
            position: self.position,
            indentation: self.depth(start),
        }
    }

    /// How deep the line of the token at `position` is.
    fn depth(&self, position: usize) -> usize {
        let start = self.input.range(position).start();
        self.input.indentation(start).len()
    }

    /// Whether the line before this one starts with a `}` as deep as this one.
    fn is_after_brace(&self) -> bool {
        let before = self.position.saturating_sub(1);
        let token = self.input.get(before);
        token.kind == SyntaxKind::RBrace
            && token.spacing == Spacing::NewLine
            && self.depth(before) == self.depth(self.position)
    }

    /// Whether the line of the current token is deeper than that of the token at `position`.
    pub(crate) fn is_deeper_than(&self, position: usize) -> bool {
        self.depth(self.position) > self.depth(position)
    }

    /// Before a token is read: if code without its `}` starts with it, the parser sees nothing after
    /// that code.
    pub(super) fn enter_open_code(&mut self) {
        let next = self.open_code.last();
        if let Some(code) = next.filter(|code| code.start == self.position) {
            self.end = code.end;
            self.errors_before = self.errors.len();
            self.words_before = self.recovered_words();
        }
    }

    /// Goes on after code without its `}`, if the list or block that started at `start` is around
    /// it. The code gives only this one message, because what the parser found in it after the `{`
    /// follows from it.
    pub(super) fn leave_open_code(&mut self, start: usize) {
        if self.end == usize::MAX {
            return;
        }
        let Some(code) = self.open_code.pop_if(|code| start <= code.start) else {
            return;
        };
        self.end = usize::MAX;
        // What is around it may miss a bracket that is in it.
        self.last_error = Some(self.position);
        // Words that were read as names there are no names in the code after it.
        self.forget_recovered_words(self.words_before);
        let brace = self.input.range(code.brace);
        let end = self.input.range(code.end).start();
        self.guessed.push(TextRange::new(brace.start(), end));
        let mut inside = self.errors.split_off(self.errors_before);
        inside
            .retain(|error| error.range.start() < brace.start() || error.rule == SpecRule::ARC_20);
        self.errors.append(&mut inside);
        let message = "this `{` is never closed with `}`";
        self.errors
            .push(SyntaxError::new(SpecRule::GRM_21, brace, message));
    }
}

/// Whether an error is about code after a `{` without its `}`. `guessed` is all such code in the order
/// of the text.
pub(super) fn is_guessed(guessed: &[TextRange], error: &SyntaxError) -> bool {
    let start = error.range.start();
    let around = guessed.partition_point(|range| range.end() <= start);
    guessed
        .get(around)
        .is_some_and(|range| range.start() <= start)
}
