//! The machinery of the parser. What it looks for is defined in `grammar`.
//!
//! The grammar does not build a tree. It writes a list of events, which `build` turns into one and
//! puts comments and whitespace back (PAT-05).

mod build;
mod input;
mod recover;

use asterion_spec::SpecRule;
use rowan::GreenNode;

use crate::kind::TokenSet;
use crate::lexer::Token;
use crate::{Entry, SyntaxError, SyntaxKind, grammar};

pub(crate) use input::Spacing;
use input::{Input, InputToken};

/// How deeply code can be nested before the parser gives up (ARC-20).
const MAX_NESTING: u32 = 200;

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
    SyntaxKind::EqEq,
    SyntaxKind::BangEq,
    SyntaxKind::Lt,
    SyntaxKind::LtEq,
    SyntaxKind::Gt,
    SyntaxKind::GtEq,
    SyntaxKind::DotDot,
    SyntaxKind::DotDotEq,
    SyntaxKind::ElseKw,
    SyntaxKind::WithKw,
    SyntaxKind::DerivingKw,
]);

/// Parses tokens into a tree that contains all of them.
pub(crate) fn parse(entry: Entry, text: &str, tokens: &[Token]) -> (GreenNode, Vec<SyntaxError>) {
    let input = Input::new(text, tokens);
    let mut parser = Parser {
        input: &input,
        position: 0,
        events: Vec::new(),
        errors: Vec::new(),
        last_error: None,
        context: Context::BLOCK,
        nesting: 0,
        statement_start: 0,
        has_declarations: false,
    };
    grammar::root(&mut parser, entry);
    let Parser {
        events, mut errors, ..
    } = parser;
    let green = build::build(events, text, tokens, &mut errors);
    (green, errors)
}

/// A step in building the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    /// Starts a node. The kind is missing while the node is not complete, and stays missing if it
    /// is given up. `parent` is the later event that starts a node around this one.
    Start {
        kind: Option<SyntaxKind>,
        parent: Option<usize>,
    },
    /// Ends the innermost node.
    Finish,
    /// Adds the next token.
    Token,
}

/// Whether a line break ends a statement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LineBreaks {
    /// In blocks.
    EndStatements,
    /// In parentheses and other brackets.
    Ignored,
}

/// Whether `Order { ... }` creates a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Records {
    Allowed,
    /// In `if x {`, the brace starts the block (GRM-13).
    Forbidden,
}

/// What the surrounding code means for an expression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Context {
    pub(crate) line_breaks: LineBreaks,
    pub(crate) records: Records,
}

impl Context {
    /// Inside `{ }` with statements.
    pub(crate) const BLOCK: Self = Self {
        line_breaks: LineBreaks::EndStatements,
        records: Records::Allowed,
    };
    /// Inside brackets whose contents are separated by commas.
    pub(crate) const BRACKETS: Self = Self {
        line_breaks: LineBreaks::Ignored,
        records: Records::Allowed,
    };
}

/// Reads tokens and writes events.
pub(crate) struct Parser<'a> {
    input: &'a Input<'a>,
    position: usize,
    events: Vec<Event>,
    errors: Vec<SyntaxError>,
    /// The token that the last error is about.
    last_error: Option<usize>,
    context: Context,
    nesting: u32,
    /// The first token of the current statement or declaration.
    statement_start: usize,
    /// Whether something other than an import was found (MOD-07).
    has_declarations: bool,
}

/// The start of a node. Without a call to [`Marker::complete`], there is no node.
#[must_use]
pub(crate) struct Marker(usize);

/// A finished node, which can still get a parent.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Completed(usize);

impl Marker {
    pub(crate) fn complete(self, p: &mut Parser<'_>, node: SyntaxKind) -> Completed {
        if let Some(Event::Start { kind, .. }) = p.events.get_mut(self.0) {
            *kind = Some(node);
        }
        p.events.push(Event::Finish);
        Completed(self.0)
    }
}

impl Completed {
    /// Starts a node that contains this one.
    pub(crate) fn precede(self, p: &mut Parser<'_>) -> Marker {
        let outer = p.start();
        if let Some(Event::Start { parent, .. }) = p.events.get_mut(self.0) {
            *parent = Some(outer.0);
        }
        outer
    }
}

impl Parser<'_> {
    pub(crate) fn start(&mut self) -> Marker {
        self.events.push(Event::Start {
            kind: None,
            parent: None,
        });
        Marker(self.events.len() - 1)
    }

    fn token(&self, ahead: usize) -> InputToken {
        self.input.get(self.position + ahead)
    }

    /// Notes that no more imports can follow.
    pub(crate) fn begin_declarations(&mut self) {
        self.has_declarations = true;
    }

    pub(crate) fn has_declarations(&self) -> bool {
        self.has_declarations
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

    pub(crate) fn records(&self) -> Records {
        self.context.records
    }

    /// Adds the current token to the tree.
    pub(crate) fn bump(&mut self) {
        if !self.at_end() {
            self.events.push(Event::Token);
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
        let found = self.eat_on_line(kind);
        if !found {
            self.expected(kind.description());
        }
        found
    }

    /// Reads `kind`, also at the start of a line.
    pub(crate) fn expect_anywhere(&mut self, kind: SyntaxKind) -> bool {
        let found = self.eat(kind);
        if !found {
            self.expected(kind.description());
        }
        found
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
        if self.last_error != Some(self.position) {
            self.last_error = Some(self.position);
            let range = if self.is_cut_off() {
                self.input.end_of_previous(self.position)
            } else {
                self.input.range(self.position)
            };
            self.errors.push(SyntaxError::new(rule, range, message));
        }
    }

    /// Runs `parse` with other rules for line breaks and records.
    pub(crate) fn within<T>(&mut self, context: Context, parse: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.context, context);
        let result = parse(self);
        self.context = outer;
        result
    }

    /// Runs `parse` for an expression that is followed by a block.
    pub(crate) fn in_header<T>(&mut self, parse: impl FnOnce(&mut Self) -> T) -> T {
        let context = Context {
            records: Records::Forbidden,
            ..self.context
        };
        self.within(context, parse)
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
}
