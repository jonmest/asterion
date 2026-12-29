//! The lexer itself. It knows whether it is in code or in a string.

use asterion_span::{TextRange, TextSize};
use asterion_spec::SpecRule;

use super::cursor::Cursor;
use super::direction;
use super::token::{Token, slice};
use crate::kind::PUNCTUATION;
use crate::{SyntaxError, SyntaxKind};

/// What surrounds the current position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// The text of a string that ends with this quote.
    String(SyntaxKind),
    /// The text of a tagged template between `"`, which may have a `\` of its own (EXP-29).
    Template,
    /// The code in `${ }`, with the number of `{` that are still open.
    Interpolation { open_braces: usize },
}

/// What a `\` means in a string if it begins no escape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OtherEscapes {
    /// It is a mistake (LEX-16).
    Wrong,
    /// It stays as it is, as in `regex"\w+"` (EXP-29).
    Kept,
}

/// Characters that are operators for bits in other languages. The parser reports them, because it
/// knows what is around them.
pub(crate) const BIT_OPERATORS: &str = "&^~";

/// A bracket that was not closed yet.
#[derive(Debug, Clone, Copy)]
pub(super) struct Bracket {
    /// The character that closes it.
    pub(super) close: char,
    pub(super) start: TextSize,
}

/// What opens and closes each kind of bracket.
const BRACKETS: &[(SyntaxKind, SyntaxKind, char)] = &[
    (SyntaxKind::LParen, SyntaxKind::RParen, ')'),
    (SyntaxKind::LBracket, SyntaxKind::RBracket, ']'),
    (SyntaxKind::LBrace, SyntaxKind::RBrace, '}'),
];

/// How many brackets are looked at to find the one that another one closes. Code cannot be nested
/// deeper (ARC-20).
const MAX_BRACKETS: usize = 200;

/// What the lexer found in a text.
#[derive(Debug)]
pub(crate) struct Lexed {
    pub(crate) tokens: Vec<Token>,
    pub(crate) errors: Vec<SyntaxError>,
    /// Where the quote of a string is missing. The rest of its line was read as well as possible.
    pub(crate) unclosed: Vec<TextSize>,
}

/// Splits `text` into tokens.
pub(crate) fn lex(text: &str) -> Lexed {
    let mut lexer = Lexer {
        text,
        brackets: Vec::new(),
        unclosed: Vec::new(),
        cursor: Cursor::new(text),
        modes: Vec::new(),
        // A token has about four letters.
        tokens: Vec::with_capacity(text.len() / 4),
        errors: Vec::new(),
    };
    while !lexer.cursor.rest().is_empty() {
        lexer.token();
    }
    let end = lexer.cursor.position();
    match lexer.modes.last() {
        Some(Mode::String(_) | Mode::Template) => {
            lexer.error_at(SpecRule::LEX_16, end, "this string never ends");
        }
        Some(Mode::Interpolation { .. }) => {
            lexer.error_at(SpecRule::LEX_18, end, "`${` is never closed with `}`");
        }
        None => {}
    }
    Lexed {
        tokens: lexer.tokens,
        errors: lexer.errors,
        unclosed: lexer.unclosed,
    }
}

pub(super) struct Lexer<'text> {
    text: &'text str,
    /// The brackets that are open.
    pub(super) brackets: Vec<Bracket>,
    pub(super) unclosed: Vec<TextSize>,
    pub(super) cursor: Cursor<'text>,
    pub(super) modes: Vec<Mode>,
    pub(super) tokens: Vec<Token>,
    pub(super) errors: Vec<SyntaxError>,
}

impl Lexer<'_> {
    /// Reads one token and at least one character.
    fn token(&mut self) {
        let start = self.cursor.position();
        let kind = match self.modes.last() {
            Some(Mode::String(quote)) => {
                let quote = *quote;
                self.string_part(quote, OtherEscapes::Wrong)
            }
            Some(Mode::Template) => self.string_part(SyntaxKind::Quote, OtherEscapes::Kept),
            Some(Mode::Interpolation { .. }) | None => self.code(),
        };
        // `None` means that a string ended early, at the end of its line.
        let Some(kind) = kind else { return };
        let range = TextRange::new(start, self.cursor.position());
        self.tokens.push(Token { kind, range });
    }

    fn code(&mut self) -> Option<SyntaxKind> {
        let first = self.cursor.peek()?;
        Some(match first {
            ' ' | '\t' | '\r' | '\n' => {
                self.cursor
                    .eat_while(|c| matches!(c, ' ' | '\t' | '\r' | '\n'));
                SyntaxKind::Whitespace
            }
            'a'..='z' | 'A'..='Z' | '_' => self.name(first),
            '0'..='9' => self.number(),
            '\'' => self.character(),
            '"' => self.open_string(),
            _ if self.cursor.rest().starts_with("//") => self.line_comment(),
            _ if self.cursor.rest().starts_with("/*") => self.block_comment(),
            _ => self.punctuation(first),
        })
    }

    fn name(&mut self, first: char) -> SyntaxKind {
        let text = self
            .cursor
            .eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
        if text == "_" {
            SyntaxKind::Underscore
        } else if let Some(keyword) = SyntaxKind::keyword(text) {
            keyword
        } else if first.is_ascii_uppercase() {
            SyntaxKind::UpperIdent
        } else {
            SyntaxKind::LowerIdent
        }
    }

    fn line_comment(&mut self) -> SyntaxKind {
        let text = self.cursor.eat_while(|c| c != '\n');
        if text.starts_with("///") {
            SyntaxKind::DocComment
        } else {
            SyntaxKind::LineComment
        }
    }

    fn block_comment(&mut self) -> SyntaxKind {
        let start = self.cursor.position();
        let mut depth = 0_usize;
        loop {
            if self.cursor.eat("/*") {
                depth += 1;
            } else if self.cursor.eat("*/") {
                depth -= 1;
            } else if self.cursor.next().is_none() {
                self.error_from(
                    SpecRule::LEX_06,
                    start,
                    "this comment is never closed with `*/`",
                );
                break;
            }
            if depth == 0 {
                break;
            }
        }
        SyntaxKind::BlockComment
    }

    fn punctuation(&mut self, first: char) -> SyntaxKind {
        let start = self.cursor.position();
        if start == TextSize::new(0) && self.cursor.eat("\u{feff}") {
            return SyntaxKind::ByteOrderMark;
        }
        let mut possible = PUNCTUATION
            .iter()
            .filter(|(text, _)| text.starts_with(first));
        let found = possible.find(|(text, _)| self.cursor.eat(text));
        let Some(&(_, kind)) = found else {
            self.cursor.next();
            if first.is_alphanumeric() {
                self.cursor.eat_while(char::is_alphanumeric);
                let message = "names consist of the letters a to z, digits, and `_`";
                self.error_from(SpecRule::LEX_07, start, message);
            } else if !BIT_OPERATORS.contains(first) && !direction::turns(first) {
                let advice = match first {
                    '#' => ": a comment starts with `//`",
                    '`' => {
                        ": text is written in `\"`, also with values in it, as in `\"${a} and ${b}\"`"
                    }
                    _ => "",
                };
                let message = format!("`{}` has no meaning here{advice}", first.escape_debug());
                self.error_from(SpecRule::LEX_23, start, message);
            }
            return SyntaxKind::Unknown;
        };
        self.note_bracket(kind, start);
        self.count_braces(kind)
    }

    fn note_bracket(&mut self, kind: SyntaxKind, start: TextSize) {
        let pair = BRACKETS
            .iter()
            .find(|(open, close, _)| kind == *open || kind == *close);
        let Some(&(open, _, close)) = pair else {
            return;
        };
        if kind == open {
            return self.brackets.push(Bracket { close, start });
        }
        let last = self.brackets.iter().rev().take(MAX_BRACKETS);
        let inside = last.take_while(|bracket| bracket.close != close).count();
        if inside < self.brackets.len().min(MAX_BRACKETS) {
            self.brackets.truncate(self.brackets.len() - inside - 1);
        }
    }

    /// Where the current line starts.
    pub(super) fn line_start(&self) -> TextSize {
        let before = slice(self.text, TextRange::up_to(self.cursor.position()));
        let line = before.rsplit('\n').next().unwrap_or_default();
        self.cursor.position() - TextSize::of(line)
    }

    /// Finds the `}` that ends an interpolation.
    fn count_braces(&mut self, kind: SyntaxKind) -> SyntaxKind {
        if let Some(Mode::Interpolation { open_braces }) = self.modes.last_mut() {
            if kind == SyntaxKind::LBrace {
                *open_braces += 1;
            } else if kind == SyntaxKind::RBrace {
                if *open_braces == 0 {
                    self.modes.pop();
                    return SyntaxKind::InterpolationEnd;
                }
                *open_braces -= 1;
            }
        }
        kind
    }

    /// Reports an error about everything from `start` to the current position.
    pub(super) fn error_from(
        &mut self,
        rule: SpecRule,
        start: TextSize,
        message: impl Into<String>,
    ) {
        let range = TextRange::new(start, self.cursor.position());
        self.errors.push(SyntaxError::new(rule, range, message));
    }

    /// Reports an error about one position.
    pub(super) fn error_at(&mut self, rule: SpecRule, position: TextSize, message: &str) {
        self.errors
            .push(SyntaxError::new(rule, TextRange::empty(position), message));
    }
}
