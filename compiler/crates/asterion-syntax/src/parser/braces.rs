//! Finds each `{` whose `}` is missing. The parser alone would notice it at the next declaration, or
//! at the end of the file. Where the `}` belongs is seen from the indentation (ARC-02).

use asterion_spec::SpecRule;

use super::state::MAX_NESTING;
use super::{Parser, Spacing};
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
                braces.open(self.brace(self.position));
            } else if self.at(SyntaxKind::RBrace) {
                let depth = self.brace(self.position).indentation;
                braces.close(starts_line.then_some(depth));
            } else if self.at_declaration() {
                let depth = self.brace(self.position).indentation;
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

    fn brace(&self, position: usize) -> Brace {
        let start = self.input.range(position).start();
        Brace {
            position,
            indentation: self.input.indentation(start).len(),
        }
    }

    /// Whether the line of the current token is deeper than that of the token at `position`.
    pub(crate) fn is_deeper_than(&self, position: usize) -> bool {
        self.brace(self.position).indentation > self.brace(position).indentation
    }

    /// Notes that the current token was read, which is a `{` or something else.
    pub(super) fn enter_open_code(&mut self) {
        let next = self.open_code.last();
        if let Some(code) = next.filter(|code| code.start == self.position) {
            self.end = code.end;
            self.errors_before = self.errors.len();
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
        self.last_error = None;
        let brace = self.input.range(code.brace);
        let mut inside = self.errors.split_off(self.errors_before);
        inside
            .retain(|error| error.range.start() < brace.start() || error.rule == SpecRule::ARC_20);
        self.errors.append(&mut inside);
        if !self.is_brace_in_string(code) {
            let message = "this `{` is never closed with `}`";
            self.errors
                .push(SyntaxError::new(SpecRule::GRM_21, brace, message));
        }
    }

    /// Whether the `}` is most likely in the text of a string that is not closed on its line, which
    /// the lexer has reported.
    fn is_brace_in_string(&self, code: OpenCode) -> bool {
        (code.brace..code.end).any(|position| {
            self.input.get(position).kind == SyntaxKind::StringText
                && self.input.get(position + 1).spacing != Spacing::Joined
                && self.input.text(position).contains('}')
        })
    }
}
