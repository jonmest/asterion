//! Continuing after an error (ARC-02).

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use super::{Context, Parser, Spacing};
use crate::kind::TokenSet;
use crate::{Said, SyntaxFix, SyntaxKind};

const OPENING: TokenSet = TokenSet::new(&[
    SyntaxKind::LParen,
    SyntaxKind::LBracket,
    SyntaxKind::LBrace,
    SyntaxKind::InterpolationStart,
]);
const CLOSING: TokenSet = TokenSet::new(&[
    SyntaxKind::RParen,
    SyntaxKind::RBracket,
    SyntaxKind::RBrace,
    SyntaxKind::InterpolationEnd,
]);

/// About an assignment in a larger expression (GRM-10).
pub(crate) const NO_VALUE: &str = "an assignment has no value: write it on a line of its own";

/// What is said about `=>` in a block, as in `each(items) { item => ... }`.
const NO_ARM: &str = "`=>` is only for the arms of a `match` and the clauses of a `handle`; a \
                      function with a parameter is written `fn(item) { ... }`";

impl Parser<'_> {
    /// Whether the current token starts a line with a declaration. Unfinished code before it
    /// should not swallow it.
    pub(crate) fn at_declaration(&self) -> bool {
        let is_function = self.at(SyntaxKind::FnKw) && !self.at_closure();
        (is_function || self.at_declaration_word()) && self.spacing(0) == Spacing::NewLine
    }

    /// Whether the current token starts a closure such as `fn(a) a + 1`. A declaration has a name
    /// after `fn`.
    pub(crate) fn at_closure(&self) -> bool {
        self.at(SyntaxKind::FnKw) && self.nth(1) == SyntaxKind::LParen
    }

    /// Whether the current token starts a line with a statement, even inside brackets.
    fn at_statement_keyword(&self) -> bool {
        let is_keyword = self.at(SyntaxKind::LetKw) || self.at(SyntaxKind::DeferKw);
        is_keyword && self.spacing(0) == Spacing::NewLine
    }

    /// Puts the current token into an error node.
    pub(crate) fn skip_token(&mut self) {
        let skipped = self.start();
        self.bump();
        skipped.complete(self, SyntaxKind::Error);
    }

    /// Reads elements separated by commas, and then `close`. Returns the number of elements.
    pub(crate) fn list(&mut self, close: SyntaxKind, mut element: impl FnMut(&mut Self)) -> usize {
        self.within(Context::BRACKETS, |p| {
            let start = p.position;
            let mut count = 0;
            while !p.at(close) && !p.at_end() {
                element(p);
                p.leave_open_code(start);
                count += 1;
                if p.eat(SyntaxKind::Comma) || p.at(close) {
                    continue;
                }
                p.expected(&format!("`,` or {}", close.description()));
                if p.at(SyntaxKind::Arrow) {
                    // Unfinished parameters. The result type can still be read.
                    return count;
                }
                p.skip_until(TokenSet::new(&[SyntaxKind::Comma, close]));
                if !p.eat(SyntaxKind::Comma) {
                    // The missing bracket was reported already.
                    p.eat(close);
                    return count;
                }
            }
            p.expect_anywhere(close);
            count
        })
    }

    /// Reads what follows a statement, arm, or declaration, and skips what does not belong there.
    pub(crate) fn separator(&mut self, separators: TokenSet, close: SyntaxKind) {
        if self.at(close) || self.at_end() || self.spacing(0) == Spacing::NewLine {
            return;
        }
        if self.at_any(separators) {
            self.bump();
            return;
        }
        // After a block, and before an arm, it is clear that the next one starts here.
        let is_clear = self.position > 0 && self.previous_text() == "}" || self.at_arm(0);
        let reported = self.missing_line_end.replace(self.position);
        // One message is enough for a line on which several are missing.
        if !reported.is_some_and(|reported| self.is_same_line_as(reported)) {
            if self.current().is_assignment() {
                self.error(SpecRule::GRM_10, NO_VALUE);
            } else if self.at(SyntaxKind::FatArrow) {
                self.error(SpecRule::GRM_01, NO_ARM);
            } else {
                let found = self.found();
                let message = format!("expected a new line or `;` before {found}");
                let fix = is_clear.then(|| self.new_line(&found));
                self.error_with(SpecRule::GRM_01, message, fix);
            }
        }
        if is_clear {
            return;
        }
        self.skip_until(separators);
        if self.at_any(separators) {
            self.bump();
        }
    }

    /// Starts a new line before the current token `found`, as deep as the line that it is on.
    fn new_line(&self, found: &str) -> SyntaxFix {
        let before = self.input.end_of_previous(self.position).end();
        SyntaxFix {
            message: format!("put {found} on a line of its own"),
            range: TextRange::new(before, self.input.range(self.position).start()),
            text: format!("\n{}", self.input.indentation(before)),
            said: Said::Below,
        }
    }

    /// Puts tokens into an error node until one of `stop`, a new statement, a declaration, or a
    /// bracket that closes the surrounding code. Brackets that open are skipped with their content.
    pub(crate) fn skip_until(&mut self, stop: TokenSet) {
        let skipped = self.start();
        let start = self.position;
        let mut open = 0_usize;
        while !self.at_end() && !self.at_declaration() {
            let ends_here = self.at_any(stop.or(CLOSING)) || self.at_new_statement();
            if open == 0 && (ends_here || self.at_statement_keyword()) {
                break;
            }
            if self.at_any(OPENING) {
                open += 1;
            } else if self.at_any(CLOSING) {
                open -= 1;
            }
            self.bump();
        }
        if self.position > start {
            skipped.complete(self, SyntaxKind::Error);
        }
    }

    /// Skips the block that starts here.
    pub(crate) fn skip_block(&mut self) {
        let skipped = self.start();
        self.bump();
        self.skip_until(TokenSet::new(&[]));
        self.eat(SyntaxKind::RBrace);
        skipped.complete(self, SyntaxKind::Error);
    }

    /// Runs `parse` until `close`, and makes sure that every round reads something.
    pub(crate) fn repeat_until(&mut self, close: SyntaxKind, mut parse: impl FnMut(&mut Self)) {
        let start = self.position;
        while !self.at(close) && !self.at_end() {
            let before = self.position;
            self.statement_start = before;
            parse(self);
            self.leave_open_code(start);
            if self.position == before {
                if self.at_declaration() && close != SyntaxKind::EndOfFile {
                    break;
                }
                self.skip_token();
            }
        }
    }
}
