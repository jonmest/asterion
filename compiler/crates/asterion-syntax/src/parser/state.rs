//! The parser itself: what it has read, and the errors it has found.

use std::mem;

use asterion_spec::SpecRule;
use rowan::GreenNode;

use super::braces::OpenCode;
use super::build;
use super::context::{Braces, Context, LineBreaks};
use super::events::Event;
use super::input::{Input, InputToken, Spacing};
use crate::kind::TokenSet;
use crate::lexer::Token;
use crate::{Entry, SyntaxError, SyntaxFix, SyntaxKind, grammar};

/// How deeply code can be nested before the parser gives up (ARC-20).
pub(super) const MAX_NESTING: usize = 200;

/// Tokens that continue the previous line, even at the start of a line (GRM-01).
const CONTINUES_LINE: TokenSet = TokenSet::new(&[
    SyntaxKind::PipeGt,
    SyntaxKind::Arrow,
    SyntaxKind::Dot,
    SyntaxKind::Plus,
    SyntaxKind::Star,
    SyntaxKind::Slash,
    SyntaxKind::Percent,
    SyntaxKind::AmpAmp,
    SyntaxKind::PipePipe,
    SyntaxKind::EqEq,
    SyntaxKind::BangEq,
    SyntaxKind::Lt,
    SyntaxKind::LtEq,
    SyntaxKind::Gt,
    SyntaxKind::GtEq,
    SyntaxKind::DotDot,
    SyntaxKind::DotDotEq,
    SyntaxKind::ElseKw,
    SyntaxKind::DoesKw,
    SyntaxKind::DerivingKw,
]);

/// Parses tokens into a tree that contains all of them.
pub(crate) fn parse(entry: Entry, text: &str, tokens: &[Token]) -> (GreenNode, Vec<SyntaxError>) {
    let input = Input::new(text, tokens);
    let mut parser = Parser {
        input: &input,
        position: 0,
        end: usize::MAX,
        open_code: Vec::new(),
        errors_before: 0,
        events: Vec::new(),
        errors: Vec::new(),
        missing_line_end: None,
        last_error: None,
        unclosed_string: None,
        context: Context::BLOCK,
        nesting: 0,
        clauses: 0,
        statement_start: 0,
        has_declarations: false,
        recovered_words: Vec::new(),
    };
    parser.find_open_code();
    grammar::root(&mut parser, entry);
    let Parser {
        events, mut errors, ..
    } = parser;
    let green = build::build(events, text, tokens, &mut errors);
    (green, errors)
}

/// Whether a name starts with a lowercase or uppercase letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NameCase {
    Lower,
    Upper,
}

impl NameCase {
    fn of(kind: SyntaxKind) -> Self {
        if kind == SyntaxKind::UpperIdent {
            Self::Upper
        } else {
            Self::Lower
        }
    }

    /// The token kind that a name of this case has in the tree.
    pub(crate) fn token(self) -> SyntaxKind {
        match self {
            Self::Lower => SyntaxKind::LowerIdent,
            Self::Upper => SyntaxKind::UpperIdent,
        }
    }
}

/// Reads tokens and writes events.
pub(crate) struct Parser<'input> {
    pub(super) input: &'input Input<'input>,
    pub(super) position: usize,
    /// Where the parser sees the end of the file, if it is in code without its `}`.
    pub(super) end: usize,
    /// The code without its `}` that was not read yet, the last one first.
    pub(super) open_code: Vec<OpenCode>,
    /// How many errors there were before the code without its `}`.
    pub(super) errors_before: usize,
    pub(super) events: Vec<Event>,
    pub(super) errors: Vec<SyntaxError>,
    /// The token before which the last line end was missing (GRM-01).
    pub(super) missing_line_end: Option<usize>,
    /// The token that the last error is about.
    pub(super) last_error: Option<usize>,
    /// The token after the last string without an end. What closes the code around the string is
    /// most likely in its text.
    unclosed_string: Option<usize>,
    context: Context,
    nesting: usize,
    /// How many clauses of a `handle` are around the code. In them, `resume` is a word (GRM-06).
    pub(super) clauses: u32,
    /// The first token of the current statement or declaration.
    pub(super) statement_start: usize,
    /// Whether something other than an import was found (MOD-07).
    has_declarations: bool,
    /// Keywords reported as a name, which later uses may read as that name for recovery.
    recovered_words: Vec<(SyntaxKind, NameCase)>,
}

impl Parser<'_> {
    fn token(&self, ahead: usize) -> InputToken {
        let position = self.position + ahead;
        if position < self.end {
            self.input.get(position)
        } else {
            self.input.end
        }
    }

    /// Notes that no more imports can follow.
    pub(crate) fn begin_declarations(&mut self) {
        self.has_declarations = true;
    }

    pub(crate) fn has_declarations(&self) -> bool {
        self.has_declarations
    }

    /// The number of the current token.
    pub(crate) fn position(&self) -> usize {
        self.position
    }

    /// The kind of the current token.
    pub(crate) fn current(&self) -> SyntaxKind {
        self.nth(0)
    }

    /// The kind of a later token.
    pub(crate) fn nth(&self, ahead: usize) -> SyntaxKind {
        self.token(ahead).kind
    }

    pub(crate) fn at(&self, kind: SyntaxKind) -> bool {
        self.current() == kind
    }

    pub(crate) fn at_any(&self, kinds: TokenSet) -> bool {
        kinds.contains(self.current())
    }

    pub(crate) fn at_end(&self) -> bool {
        self.at(SyntaxKind::EndOfFile)
    }

    /// Whether the current token is this name, for words that are not keywords (GRM-06).
    pub(crate) fn at_word(&self, word: &str) -> bool {
        self.at(SyntaxKind::LowerIdent) && self.current_text() == word
    }

    /// The text of the current token.
    pub(crate) fn current_text(&self) -> &str {
        self.input.text(self.position)
    }

    /// The text of the token after the current one.
    pub(crate) fn text_after(&self) -> &str {
        self.input.text(self.position + 1)
    }

    /// The space before a later token.
    pub(crate) fn spacing(&self, ahead: usize) -> Spacing {
        self.token(ahead).spacing
    }

    /// Whether the current token starts a new statement, because it is on a new line.
    pub(crate) fn at_new_statement(&self) -> bool {
        self.context.line_breaks == LineBreaks::EndStatements
            && self.spacing(0) == Spacing::NewLine
            && !self.at_any(CONTINUES_LINE)
    }

    /// Whether the current token is `kind` and belongs to the code before it.
    pub(crate) fn continues_with(&self, kind: SyntaxKind) -> bool {
        self.at(kind) && !self.at_new_statement()
    }

    pub(crate) fn braces(&self) -> Braces {
        self.context.braces
    }

    /// Adds the current token to the tree.
    pub(crate) fn bump(&mut self) {
        if !self.at_end() {
            self.enter_open_code();
            self.events.push(Event::Token);
            self.position += 1;
        }
    }

    /// Adds the current token to the tree as `kind`.
    pub(crate) fn bump_as(&mut self, kind: SyntaxKind) {
        if !self.at_end() {
            self.events.push(Event::TokenAs(kind));
            self.position += 1;
        }
    }

    pub(crate) fn eat(&mut self, kind: SyntaxKind) -> bool {
        let found = self.at(kind);
        if found {
            self.bump();
        }
        found
    }

    /// Like [`Parser::eat`], but the token has to belong to the code before it.
    pub(crate) fn eat_on_line(&mut self, kind: SyntaxKind) -> bool {
        self.continues_with(kind) && self.eat(kind)
    }

    /// Reads `kind` or reports that it is missing.
    pub(crate) fn expect(&mut self, kind: SyntaxKind) -> bool {
        if Self::name_expected(kind) && self.keyword_as_name(NameCase::of(kind)) {
            return true;
        }
        let found = self.eat_on_line(kind);
        if !found {
            self.expected(kind.description());
        }
        found
    }

    /// Reads `kind`, also at the start of a line.
    pub(crate) fn expect_anywhere(&mut self, kind: SyntaxKind) -> bool {
        if Self::name_expected(kind) && self.keyword_as_name(NameCase::of(kind)) {
            return true;
        }
        let found = self.eat(kind);
        if !found {
            self.expected(kind.description());
        }
        found
    }

    /// Whether `kind` is one of the two kinds of name.
    fn name_expected(kind: SyntaxKind) -> bool {
        matches!(kind, SyntaxKind::LowerIdent | SyntaxKind::UpperIdent)
    }

    /// Whether the current token is a keyword already reported as a name.
    pub(crate) fn at_recovered_keyword(&self) -> bool {
        self.current().is_keyword_token() && self.recovered(self.current()).is_some()
    }

    /// How a keyword already reported as a name was written there, if it was.
    pub(crate) fn recovered_case(&self) -> Option<NameCase> {
        self.recovered(self.current())
    }

    fn recovered(&self, kind: SyntaxKind) -> Option<NameCase> {
        let found = self
            .recovered_words
            .iter()
            .find(|(other, _)| *other == kind);
        found.map(|(_, case)| *case)
    }

    /// Reports a keyword used where a name belongs, and binds it as that name.
    pub(crate) fn keyword_as_name(&mut self, case: NameCase) -> bool {
        let kind = self.current();
        if !kind.is_keyword_token() {
            return false;
        }
        if self.recovered(kind).is_none() {
            self.recovered_words.push((kind, case));
            self.report_keyword(case);
        }
        self.bump_as(case.token());
        true
    }

    /// Reads a keyword where a name belongs, which was already declared or is only an error.
    pub(crate) fn keyword_name(&mut self, case: NameCase) -> bool {
        let kind = self.current();
        if !kind.is_keyword_token() {
            return false;
        }
        if self.recovered(kind).is_some() {
            self.bump_as(case.token());
        } else {
            self.report_keyword(case);
            self.bump();
        }
        true
    }

    fn report_keyword(&mut self, case: NameCase) {
        let word = self.current_text().to_owned();
        let suggestion = suggested_name(&word, case);
        let message = format!(
            "`{word}` is a word of the language and cannot be a name: choose another name, such as \
             `{suggestion}`"
        );
        self.error(SpecRule::LEX_11, message);
    }

    /// Reports that `what` should be here.
    pub(crate) fn expected(&mut self, what: &str) {
        let message = if self.is_cut_off() && !self.at_end() {
            format!("expected {what} before the end of the line")
        } else {
            format!("expected {what}, found {}", self.found())
        };
        self.error(SpecRule::GRM_21, message);
    }

    /// Describes the current token. Names and numbers are shown as they are.
    pub(crate) fn found(&self) -> String {
        const SHOWN: TokenSet = TokenSet::new(&[
            SyntaxKind::LowerIdent,
            SyntaxKind::UpperIdent,
            SyntaxKind::Integer,
            SyntaxKind::Float,
        ]);
        if self.at_any(SHOWN) {
            format!("`{}`", self.current_text())
        } else {
            self.current().description().to_owned()
        }
    }

    /// Whether the statement ended too early, so that the current token is not part of it.
    fn is_cut_off(&self) -> bool {
        self.at_end() || self.at_new_statement() && self.position != self.statement_start
    }

    /// Reports an error about the current token. Only the first error at each token counts,
    /// because the others are usually caused by it.
    pub(crate) fn error(&mut self, rule: SpecRule, message: impl Into<String>) {
        self.error_with(rule, message, None);
    }

    /// Reports the current token, for which the message says to write `meant`.
    pub(crate) fn error_meant(&mut self, rule: SpecRule, message: String, meant: &str) {
        let change = SyntaxFix::to(meant, self.input.range(self.position));
        self.error_with(rule, message, Some(change));
    }

    /// Like [`Parser::error`], with a change that solves it.
    pub(super) fn error_with(
        &mut self,
        rule: SpecRule,
        message: impl Into<String>,
        fix: Option<SyntaxFix>,
    ) {
        // The lexer has reported what it does not know.
        if self.last_error != Some(self.position) && !self.at(SyntaxKind::Unknown) {
            self.last_error = Some(self.position);
            let range = if self.is_cut_off() {
                self.input.end_of_previous(self.position)
            } else {
                self.input.range(self.position)
            };
            let mut error = SyntaxError::new(rule, range, message);
            error.fix = fix;
            self.errors.push(error);
        }
    }

    /// Notes that the string before the current token has no end, which the lexer has reported.
    pub(crate) fn after_unclosed_string(&mut self) {
        self.unclosed_string = Some(self.position);
        self.last_error = Some(self.position);
    }

    /// Whether the token before the current one is the last of a string without an end.
    pub(super) fn is_after_unclosed_string(&self) -> bool {
        self.unclosed_string == Some(self.position)
    }

    /// Right after a `..`: reports a third dot, which a person used to other languages writes
    /// (`...tail`), and skips it, so that the rest is read as if there were two (GRM-19).
    pub(crate) fn skip_third_dot(&mut self) {
        if !self.at(SyntaxKind::Dot) || self.spacing(0) != Spacing::Joined {
            return;
        }
        let name = (self.nth(1) == SyntaxKind::LowerIdent && self.spacing(1) == Spacing::Joined)
            .then(|| self.input.text(self.position + 1));
        let message = match name {
            Some(name) => format!("write the rest with two dots, as in `..{name}`"),
            None => "write `..` with two dots, not three".to_owned(),
        };
        let first = self.input.range(self.position.saturating_sub(1));
        let range = first.cover(self.input.range(self.position));
        self.last_error = Some(self.position);
        self.errors
            .push(SyntaxError::new(SpecRule::GRM_19, range, message));
        // Not an error node: the rest is understood, so the code around it is checked.
        self.bump();
    }

    /// Runs `parse` with other rules for line breaks and braces.
    pub(crate) fn within<T>(&mut self, context: Context, parse: impl FnOnce(&mut Self) -> T) -> T {
        let outer = mem::replace(&mut self.context, context);
        let result = parse(self);
        self.context = outer;
        result
    }

    /// Runs `parse` for an expression that is followed by a block.
    pub(crate) fn in_header<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let context = Context {
            braces: Braces::Forbidden,
            ..self.context
        };
        self.within(context, parse)
    }

    pub(crate) fn has_let_else(&self) -> bool {
        self.context.has_let_else
    }

    /// Runs `parse` for the value of a `let` whose pattern may not fit.
    pub(crate) fn before_let_else<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let context = Context {
            has_let_else: true,
            ..self.context
        };
        self.within(context, parse)
    }

    /// The text of the token before the current one.
    pub(crate) fn previous_text(&self) -> &str {
        self.input.text(self.position.saturating_sub(1))
    }

    /// Runs `parse` one level deeper. At the limit, the rest of the file becomes an error node.
    pub(crate) fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Option<T>) -> Option<T> {
        if self.nesting == MAX_NESTING {
            self.error(
                SpecRule::ARC_20,
                format!("code is nested more than {MAX_NESTING} levels deep"),
            );
            let rest = self.start();
            while !self.at_end() {
                self.bump();
            }
            rest.complete(self, SyntaxKind::Error);
            return None;
        }
        self.nesting += 1;
        let result = parse(self);
        self.nesting -= 1;
        result
    }

    /// Runs `parse` for a block, in which [`Parser::nest_rest`] counts.
    pub(crate) fn in_block(&mut self, parse: impl FnOnce(&mut Self)) {
        let outer = self.nesting;
        self.within(Context::BLOCK, parse);
        self.nesting = outer;
    }

    /// Counts the rest of the block as one level deeper. At the limit, the next expression or
    /// pattern in it is reported.
    pub(crate) fn nest_rest(&mut self) {
        self.nesting = MAX_NESTING.min(self.nesting + 1);
    }
}

/// Another name that is always valid where a name belongs.
fn suggested_name(word: &str, case: NameCase) -> String {
    let mut name = String::new();
    for (index, ch) in word.chars().enumerate() {
        if index == 0 {
            let first = match case {
                NameCase::Upper => ch.to_ascii_uppercase(),
                NameCase::Lower => ch.to_ascii_lowercase(),
            };
            name.push(first);
        } else {
            name.push(ch);
        }
    }
    name.push_str(match case {
        NameCase::Upper => "Value",
        NameCase::Lower => "_value",
    });
    name
}
