//! Operators, brackets, and words of other languages in places where nothing of Asterion starts with
//! them. Each is reported once with how to write it, and read as what it was meant for (ARC-22).

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use crate::error::Said;
use crate::kind::TokenSet;
use crate::parser::mistakes::ARGUMENT;
use crate::parser::{Braces, Parser, Spacing};
use crate::{SyntaxFix, SyntaxKind};

/// What ends the statement of `count++`.
const STEP_END: TokenSet = TokenSet::new(&[
    SyntaxKind::EndOfFile,
    SyntaxKind::RBrace,
    SyntaxKind::RParen,
    SyntaxKind::Semicolon,
]);

impl Parser<'_> {
    fn next_on_line(&self, ahead: usize) -> Option<SyntaxKind> {
        (self.spacing(ahead) != Spacing::NewLine).then(|| self.nth(ahead))
    }

    /// The operator that the current word stands for in another language.
    fn operator_of_word(&self) -> Option<SyntaxKind> {
        if self.at_word("and") {
            Some(SyntaxKind::AmpAmp)
        } else if self.at_word("or") {
            Some(SyntaxKind::PipePipe)
        } else {
            None
        }
    }

    /// Whether one of `operators` follows a value here, also as the word `and` or `or`.
    pub(crate) fn at_operator(&self, operators: TokenSet) -> bool {
        let word = self.operator_of_word();
        let is_word = word.is_some_and(|kind| operators.contains(kind));
        (self.at_any(operators) || is_word) && !self.at_new_statement()
    }

    /// Reads the operator here, also one that is written as a word or with one more character.
    pub(crate) fn bump_operator(&mut self) {
        if let Some(kind) = self.operator_of_word() {
            let written = self.current_text();
            let meant = if kind == SyntaxKind::AmpAmp {
                "&&"
            } else {
                "||"
            };
            let message = format!("there is no `{written}`; write `{meant}`");
            self.error_meant(SpecRule::GRM_21, message, meant);
            return self.bump_as(kind);
        }
        let kind = self.current();
        let text = self.current_text().to_owned();
        let next = self.nth(1);
        if matches!(kind, SyntaxKind::EqEq | SyntaxKind::BangEq) && next == SyntaxKind::Eq {
            let message = format!("there is no `{text}=`; write `{text}`");
            let both = self.input.range(self.position);
            let both = both.cover(self.input.range(self.position.saturating_add(1)));
            let change = SyntaxFix::to(&text, both);
            self.error_with(SpecRule::GRM_21, message, Some(change));
            self.bump();
            self.skip_token();
        } else if kind == SyntaxKind::Lt && next == SyntaxKind::Gt {
            let both = self.input.range(self.position);
            let both = both.cover(self.input.range(self.position.saturating_add(1)));
            let change = SyntaxFix::to("!=", both);
            self.error_with(
                SpecRule::GRM_21,
                "there is no `<>`; write `!=`",
                Some(change),
            );
            self.bump_as(SyntaxKind::BangEq);
            self.skip_token();
        } else if kind == SyntaxKind::Star && next == SyntaxKind::Star {
            self.error(SpecRule::GRM_21, "there is no `**`; write `value.pow(3)`");
            self.bump();
            self.skip_token();
        } else {
            self.bump();
        }
    }

    /// What is wrong with the operator here, if a `=` follows it that is not a part of it (EXP-54).
    pub(crate) fn wrong_assignment(&self) -> Option<String> {
        const LOGIC: TokenSet = TokenSet::new(&[SyntaxKind::AmpAmp, SyntaxKind::PipePipe]);
        const ARITHMETIC: TokenSet = TokenSet::new(&[
            SyntaxKind::Plus,
            SyntaxKind::Minus,
            SyntaxKind::Star,
            SyntaxKind::Slash,
            SyntaxKind::Percent,
        ]);
        let symbol = self.current_text();
        if self.nth(1) != SyntaxKind::Eq {
            None
        } else if self.at_any(LOGIC) {
            let advice = format!("write `value = value {symbol} ...`");
            Some(format!("there is no `{symbol}=`; {advice}"))
        } else if self.at_any(ARITHMETIC) {
            Some(format!("write `{symbol}=` without a space in it"))
        } else {
            None
        }
    }

    /// Whether `++` or `--` is here, at the end of a statement.
    pub(crate) fn at_step(&self) -> bool {
        let kind = self.current();
        matches!(kind, SyntaxKind::Plus | SyntaxKind::Minus)
            && self.nth(1) == kind
            && self
                .next_on_line(2)
                .is_none_or(|after| STEP_END.contains(after))
    }

    /// Reports the operator that [`Parser::at_step`] found, and reads it. What it changes starts
    /// at `start`.
    pub(crate) fn skip_step(&mut self, start: usize) {
        let sign = self.current_text();
        let place = self.input.range(start);
        let whole = place.cover(self.input.range(self.position.saturating_add(1)));
        let place = place.cover(self.input.range(self.position.saturating_sub(1)));
        let meant = format!("{} {sign}= 1", self.input.slice(place));
        let message = format!("there is no `{sign}{sign}`; write `{meant}`");
        let change = SyntaxFix::to(&meant, whole);
        self.error_with(SpecRule::GRM_21, message, Some(change));
        self.bump();
        self.bump();
    }

    /// Whether `not` stands before a value.
    pub(crate) fn at_not(&self) -> bool {
        let next = self.next_on_line(1);
        self.at_word("not") && next.is_some_and(|next| ARGUMENT.contains(next))
    }

    /// Reads `-` or `!`, and reports `not`, which is read as `!`.
    pub(crate) fn bump_prefix(&mut self) {
        if self.at_not() {
            self.error(
                SpecRule::GRM_21,
                "there is no `not`; write `!` before the condition",
            );
            self.bump_as(SyntaxKind::Bang);
        } else {
            self.bump();
        }
    }

    /// Skips the `&` or `&mut` before a value or a type, which other languages have for references.
    pub(crate) fn skip_reference(&mut self) {
        while self.at(SyntaxKind::Unknown) && self.current_text() == "&" {
            let message = "there are no references: a value is passed as it is; leave out the `&`";
            self.error(SpecRule::LEX_23, message);
            self.skip_token();
            if self.at(SyntaxKind::MutKw) {
                self.skip_token();
            }
        }
    }

    /// Whether a value goes on with `? a : b`, `?? b`, or `in b`. Two `?` with no value after them are
    /// two failures that go on (EFF-19).
    pub(crate) fn at_choice(&self) -> bool {
        if self.at(SyntaxKind::InKw) {
            return !self.at_new_statement();
        }
        let is_argument = |ahead| {
            let next = self.next_on_line(ahead);
            next.is_some_and(|next| ARGUMENT.contains(next))
        };
        self.continues_with(SyntaxKind::Question)
            && (is_argument(1) || self.nth(1) == SyntaxKind::Question && is_argument(2))
    }

    /// Reports the operator that [`Parser::at_choice`] found, and skips it.
    pub(crate) fn skip_choice(&mut self) {
        if self.at(SyntaxKind::InKw) {
            self.error(
                SpecRule::GRM_21,
                "`in` is only for loops; write `items.contains(value)`",
            );
        } else if self.nth(1) == SyntaxKind::Question {
            self.error(
                SpecRule::GRM_21,
                "there is no `??`; write `value.unwrap_or(other)`",
            );
            self.bump();
        } else {
            self.error(
                SpecRule::GRM_21,
                "there is no `? :`; write `if condition { a } else { b }`",
            );
        }
        self.bump();
    }

    /// Whether the word `try` stands before code, as in languages that have it.
    pub(crate) fn at_try(&self) -> bool {
        const BRACKETS: TokenSet = TokenSet::new(&[SyntaxKind::LParen, SyntaxKind::LBracket]);
        const WORDS: TokenSet = TokenSet::new(&[
            SyntaxKind::LBrace,
            SyntaxKind::SelfKw,
            SyntaxKind::SelfTypeKw,
            SyntaxKind::IfKw,
            SyntaxKind::MatchKw,
            SyntaxKind::ForKw,
            SyntaxKind::WhileKw,
        ]);
        self.at_word("try")
            && self.next_on_line(1).is_some_and(|next| {
                let is_apart = self.spacing(1) == Spacing::SameLine;
                ARGUMENT.contains(next)
                    || WORDS.contains(next)
                    || is_apart && BRACKETS.contains(next)
            })
    }

    /// Reports and skips the `try` that [`Parser::at_try`] found.
    // [EFF-19]
    pub(crate) fn skip_try(&mut self) {
        let word = self.input.range(self.position);
        let (message, fix) = if self.nth(1) == SyntaxKind::LBrace {
            let fix = SyntaxFix {
                message: "write `attempt { ... }`, with a `?` after each call that can fail"
                    .to_owned(),
                range: word,
                text: "attempt".to_owned(),
                said: Said::Below,
            };
            let message = "there is no `try`: `attempt` of the prelude gives one `Result` for a \
                           block";
            (message, fix)
        } else {
            let end = self.input.range(self.position + 1).start();
            let fix = SyntaxFix {
                message: "leave out `try`; to pass the failure on, write `?` after the call"
                    .to_owned(),
                range: TextRange::new(word.start(), end),
                text: String::new(),
                said: Said::Below,
            };
            let message = "there is no `try`: the call of a function that can fail gives a \
                           `Result`";
            (message, fix)
        };
        self.error_with(SpecRule::EFF_19, message, Some(fix));
        self.skip_token();
    }

    /// After the code of a `try`: skips the `catch`, `except`, or `else` of other languages with
    /// its block, about which the message at the `try` says enough.
    pub(crate) fn skip_catch(&mut self) {
        let is_word = self.at_word("catch") || self.at_word("except");
        if !is_word && !self.at(SyntaxKind::ElseKw) || self.spacing(0) == Spacing::NewLine {
            return;
        }
        // In `let Ok(a) = try f() else { ... }`, the `else` is that of the `let`.
        if !is_word && self.has_let_else() {
            return;
        }
        self.skip_until(TokenSet::new(&[SyntaxKind::LBrace]));
        if self.at(SyntaxKind::LBrace) {
            self.skip_block();
        }
    }

    /// Whether `&& let` follows in the header of an `if` or a loop, which starts here.
    pub(crate) fn has_let_after_and(&self) -> bool {
        const END: TokenSet = TokenSet::new(&[
            SyntaxKind::EndOfFile,
            SyntaxKind::LBrace,
            SyntaxKind::RBrace,
            SyntaxKind::Semicolon,
            SyntaxKind::LetKw,
            SyntaxKind::IfKw,
            SyntaxKind::WhileKw,
        ]);
        let mut ahead = 0;
        while !END.contains(self.nth(ahead)) {
            ahead = self.after_brackets(ahead);
        }
        let is_and = |ahead| self.nth(ahead) == SyntaxKind::AmpAmp;
        self.nth(ahead) == SyntaxKind::LetKw && ahead.checked_sub(1).is_some_and(is_and)
    }

    /// Whether the fields of a record follow its name in the header of an `if` or a loop, where a
    /// block starts with the first `{`. Reports them.
    pub(crate) fn report_record_in_header(&mut self) -> bool {
        let is_record = self.nth(1) == SyntaxKind::LowerIdent && self.nth(2) == SyntaxKind::Colon;
        if self.braces() == Braces::Allowed || !is_record {
            return false;
        }
        self.error(
            SpecRule::GRM_13,
            "a record before the block of `if`, `match`, `for`, `while`, or `handle` goes in \
             parentheses, as in `if (Point { x: 1 }) == point {`",
        );
        true
    }

    /// Skips `for (let i = 0; i < n; i++) { ... }` after its `for`. `false` for another loop.
    pub(crate) fn skip_counting_loop(&mut self) -> bool {
        let word = self.nth(1);
        let is_let = word == SyntaxKind::LetKw || self.nth(3) == SyntaxKind::Eq;
        if !self.at(SyntaxKind::LParen) || !is_let {
            return false;
        }
        self.error(
            SpecRule::GRM_21,
            "a loop that counts is written `for i in 0..n { ... }`",
        );
        self.skip_until(TokenSet::new(&[SyntaxKind::LBrace]));
        if self.at(SyntaxKind::LBrace) {
            self.skip_block();
        }
        true
    }

    /// Reports and skips the `(` of `for (item in items)` and `for (item: Item in items)`.
    pub(crate) fn skip_loop_parenthesis(&mut self) -> bool {
        let is_open = self.at(SyntaxKind::LParen)
            && matches!(self.nth(2), SyntaxKind::InKw | SyntaxKind::Colon);
        if is_open {
            self.error(
                SpecRule::GRM_21,
                "a loop has no parentheses: write `for item in items { ... }`",
            );
            self.skip_token();
        }
        is_open
    }

    /// Reports and skips the `:` of `for item : items { ... }`, which other languages have for `in`.
    /// `false` if a type can follow, as in `for item: shop.Item in items { ... }`.
    // [EXP-19]
    pub(crate) fn skip_colon_for_in(&mut self) -> bool {
        const END: TokenSet = TokenSet::new(&[
            SyntaxKind::EndOfFile,
            SyntaxKind::InKw,
            SyntaxKind::Eq,
            SyntaxKind::LBrace,
            SyntaxKind::RBrace,
            SyntaxKind::Semicolon,
        ]);
        if !self.at(SyntaxKind::Colon) || self.nth(1) != SyntaxKind::LowerIdent {
            return false;
        }
        let mut ahead = 1;
        while !END.contains(self.nth(ahead)) {
            ahead = self.after_brackets(ahead);
        }
        let has_no_in = self.nth(ahead) == SyntaxKind::LBrace;
        if has_no_in {
            self.error(
                SpecRule::GRM_21,
                "`in` goes before what a loop goes through, as in `for item in items { ... }`",
            );
            self.skip_token();
        }
        has_no_in
    }

    /// The token that closes the brackets with types that start here, if there are any. Reports
    /// `<`, which other languages have for them.
    pub(crate) fn type_brackets(&mut self, example: &str) -> Option<SyntaxKind> {
        if self.continues_with(SyntaxKind::LBracket) {
            return Some(SyntaxKind::RBracket);
        }
        if !self.continues_with(SyntaxKind::Lt) {
            return None;
        }
        let message = format!("types go in `[ ]`, as in `{example}`");
        self.error(SpecRule::GRM_21, message);
        Some(SyntaxKind::Gt)
    }

    /// Whether `: Type` follows the parameters of a function. Reports it.
    pub(crate) fn at_result_colon(&mut self) -> bool {
        let is_colon = self.continues_with(SyntaxKind::Colon);
        if is_colon {
            self.error(
                SpecRule::GRM_21,
                "the type of the result goes after `->`, as in `fn half(n: i32) -> i32`",
            );
        }
        is_colon
    }

    /// Reports the `{` of `import { Time } from ...` and `import std/time with { Time }`.
    pub(crate) fn report_import_braces(&mut self) {
        if self.at(SyntaxKind::LBrace) {
            self.error(
                SpecRule::GRM_21,
                "imported names have no braces, as in `import std/time with Time, Duration`",
            );
        }
    }

    /// Reports and skips a word that other languages have before a declaration.
    pub(crate) fn skip_declaration_word(&mut self) {
        let advice = if self.at_word("export") || self.at_word("public") {
            "write `pub` before a declaration that other modules can use"
        } else if self.at_word("async") {
            "there is no `async`: a function that waits says so with its effects, as in \
             `fn load() -> String does Async`"
        } else {
            return;
        };
        let next = self.next_on_line(1);
        if next.is_some_and(|next| next.is_keyword_token() || self.is_word(1)) {
            self.error(SpecRule::GRM_21, advice);
            self.skip_token();
        }
    }
}
