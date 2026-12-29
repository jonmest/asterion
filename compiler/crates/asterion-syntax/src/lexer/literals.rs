//! Numbers, characters, and strings.

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use super::cursor::Cursor;
use super::lex::{Bracket, Lexer, Mode, OtherEscapes};
use crate::{Said, SyntaxFix, SyntaxKind};

const INTEGER_SUFFIXES: &[&str] = &[
    "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "usize",
];
const FLOAT_SUFFIXES: &[&str] = &["f32", "f64"];
const CLOSING_LINE: &str = "the closing `\"\"\"` goes on a line of its own";
/// How many characters after a string are looked at for brackets that it took.
const MAX_CLOSERS: usize = 100;
const NOT_CLOSED: &str = "this string is not closed on its line; a text of several lines goes \
                          between `\"\"\"` and `\"\"\"`";

impl<'text> Lexer<'text> {
    pub(super) fn number(&mut self) -> SyntaxKind {
        if self.follows_dot() {
            self.cursor.eat_while(|c| c.is_ascii_digit());
            return SyntaxKind::Integer;
        }
        let start = self.cursor.position();
        for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
            if self.cursor.eat(prefix) {
                let digits = self.cursor.eat_while(|c| c.is_digit(radix) || c == '_');
                if !digits.contains(|c| c != '_') {
                    let message = format!("`{prefix}` needs digits after it");
                    self.error_from(SpecRule::LEX_12, start, message);
                }
                self.suffix(INTEGER_SUFFIXES, SpecRule::LEX_13);
                return SyntaxKind::Integer;
            }
        }
        self.digits();
        let has_fraction = self.fraction();
        if self.exponent() || has_fraction {
            self.suffix(FLOAT_SUFFIXES, SpecRule::LEX_14);
            SyntaxKind::Float
        } else {
            self.suffix(INTEGER_SUFFIXES, SpecRule::LEX_13);
            SyntaxKind::Integer
        }
    }

    /// In `pair.0.1`, the digits are two tuple indices rather than the number `0.1`.
    fn follows_dot(&self) -> bool {
        self.tokens
            .last()
            .is_some_and(|token| token.kind == SyntaxKind::Dot)
    }

    fn digits(&mut self) {
        self.cursor.eat_while(|c| c.is_ascii_digit() || c == '_');
    }

    /// Reads `.5` but leaves `..` and `.abs()` alone.
    fn fraction(&mut self) -> bool {
        let mut next = self.cursor.rest().chars();
        let found = next.next() == Some('.') && next.next().is_some_and(|c| c.is_ascii_digit());
        if found {
            self.cursor.next();
            self.digits();
        }
        found
    }

    fn exponent(&mut self) -> bool {
        let rest = self.cursor.rest();
        let Some(digits) = rest.strip_prefix(['e', 'E']) else {
            return false;
        };
        let digits = digits.strip_prefix(['+', '-']).unwrap_or(digits);
        let found = digits.starts_with(|c: char| c.is_ascii_digit());
        if found {
            self.cursor.next();
            if !self.cursor.eat("+") {
                self.cursor.eat("-");
            }
            self.digits();
        }
        found
    }

    fn suffix(&mut self, allowed: &[&str], rule: SpecRule) {
        let start = self.cursor.position();
        let suffix = self
            .cursor
            .eat_while(|c| c.is_ascii_alphanumeric() || c == '_');
        if !suffix.is_empty() && !allowed.contains(&suffix) {
            let message = format!("`{suffix}` cannot follow this number");
            self.error_from(rule, start, message);
        }
    }

    pub(super) fn character(&mut self) -> SyntaxKind {
        let start = self.cursor.position();
        let whole = self.cursor.rest();
        self.cursor.next();
        match self.cursor.peek() {
            Some('\\') => self.escape('\'', OtherEscapes::Wrong),
            Some('\'' | '\n') | None => {
                self.error_from(
                    SpecRule::LEX_15,
                    start,
                    "a character goes between the quotes",
                );
            }
            Some(_) => {
                self.cursor.next();
            }
        }
        if !self.cursor.eat("'") {
            self.cursor.eat_while(char::is_alphanumeric);
            let is_closed = self.cursor.eat("'");
            let message = "expected `'` after one character; strings use `\"`";
            self.error_from(SpecRule::LEX_15, start, message);
            if is_closed {
                self.offer_string(whole, TextRange::new(start, self.cursor.position()));
            }
        }
        SyntaxKind::Char
    }

    /// Offers `"abc"` for `'abc'`, with which `text` starts. It is at `range`, and was reported.
    fn offer_string(&mut self, text: &str, range: TextRange) {
        let written = text.get(..usize::from(range.len())).unwrap_or_default();
        let inside = written.trim_matches('\'');
        let is_plain = !inside.contains(['"', '\\', '$']);
        if let Some(error) = self.errors.last_mut().filter(|_| is_plain) {
            let text = format!("\"{inside}\"");
            error.fix = Some(SyntaxFix {
                message: format!("write it as text: `{text}`"),
                range,
                text,
                said: Said::InMessage,
            });
        }
    }

    /// Reads an escape. `quote` is the quote that can be escaped here.
    fn escape(&mut self, quote: char, others: OtherEscapes) {
        let start = self.cursor.position();
        self.cursor.next();
        if others == OtherEscapes::Kept && !begins_escape(self.cursor.rest(), quote) {
            return;
        }
        let letter = self.cursor.next();
        let valid = match letter {
            Some('n' | 'r' | 't' | '\\' | '$') => true,
            Some('u') => self.unicode_escape(),
            Some(other) => other == quote,
            None => false,
        };
        if !valid {
            let message = match letter {
                // Other languages write characters that nobody sees, such as Escape, in these ways.
                Some('a' | 'b' | 'e' | 'f' | 'v' | 'x' | '0'..='9') => {
                    "unknown escape; write the number of a character, such as `\\u{1b}` for Escape, \
                     or `\\\\` for a backslash"
                }
                Some('u') => {
                    "`\\u{...}` has the number of a character in hexadecimal digits, from 0 to 10FFFF \
                     without D800 to DFFF"
                }
                _ => "unknown escape; use `\\\\` for a backslash",
            };
            self.error_from(SpecRule::LEX_16, start, message);
        }
    }

    /// Reads `{1F600}`.
    fn unicode_escape(&mut self) -> bool {
        if !self.cursor.eat("{") {
            return false;
        }
        let digits = self.cursor.eat_while(|c| c.is_ascii_hexdigit());
        let number = u32::from_str_radix(digits, 16).ok();
        self.cursor.eat("}") && number.and_then(char::from_u32).is_some()
    }

    pub(super) fn open_string(&mut self) -> SyntaxKind {
        let start = self.cursor.position();
        let before = self.tokens.last();
        if !self.cursor.eat("\"\"\"") {
            self.cursor.next();
            // A name directly before the quote is a tag (LEX-19).
            let is_tagged = before.is_some_and(|token| token.kind == SyntaxKind::LowerIdent);
            self.modes.push(if is_tagged {
                Mode::Template
            } else {
                Mode::String(SyntaxKind::Quote)
            });
            return SyntaxKind::Quote;
        }
        let line = self.cursor.rest().split('\n').next().unwrap_or_default();
        if !line.trim().is_empty() {
            let message = "the text of a multiline string starts on the next line";
            self.error_from(SpecRule::LEX_17, start, message);
        }
        self.modes.push(Mode::String(SyntaxKind::RawQuote));
        SyntaxKind::RawQuote
    }

    /// Reads text, `${`, or the closing quote. Returns `None` if the string ends without a quote.
    pub(super) fn string_part(
        &mut self,
        quote: SyntaxKind,
        others: OtherEscapes,
    ) -> Option<SyntaxKind> {
        let closing = if quote == SyntaxKind::Quote {
            "\""
        } else {
            "\"\"\""
        };
        let start = self.cursor.position();
        if self.cursor.eat(closing) {
            let previous = self.tokens.last().map(|token| token.kind);
            if quote == SyntaxKind::RawQuote && previous == Some(SyntaxKind::InterpolationEnd) {
                self.error_from(SpecRule::LEX_17, start, CLOSING_LINE);
            }
            self.modes.pop();
            return Some(quote);
        }
        if self.cursor.eat("${") {
            self.modes.push(Mode::Interpolation { open_braces: 0 });
            return Some(SyntaxKind::InterpolationStart);
        }
        if quote == SyntaxKind::RawQuote {
            self.raw_string_text();
            return Some(SyntaxKind::StringText);
        }
        let before = self.cursor;
        self.string_text(others);
        let ends_line = self.cursor.peek().is_none_or(|next| next == '\n');
        if !ends_line {
            return Some(SyntaxKind::StringText);
        }
        let rest = self.cursor.rest();
        if let Some(lines) = quote_after_lines(rest).and_then(|end| rest.get(..end)) {
            // The lines are text as well, so that their words are not read as code.
            self.error_at(SpecRule::LEX_16, self.cursor.position(), NOT_CLOSED);
            self.cursor.eat(lines);
            return Some(SyntaxKind::StringText);
        }
        self.modes.pop();
        self.cut_string(before);
        (start < self.cursor.position()).then_some(SyntaxKind::StringText)
    }

    /// Ends a string whose quote was forgotten, and whose last text started at `before`, where the
    /// quote most likely belongs: before the brackets that close code from before the string, as in
    /// `print_line("a) }`. They are read as code then.
    fn cut_string(&mut self, before: Cursor<'text>) {
        let length = self.cursor.position() - before.position();
        let text = before.rest().get(..usize::from(length));
        let text = text.unwrap_or_default();
        let end = text
            .trim_end_matches([')', ']', '}', '{', ',', ';', ' '])
            .len();
        let mut ends = (end..=text.len()).take(MAX_CLOSERS);
        let end = ends.find(|end| self.closes_code(text.get(*end..).unwrap_or_default()));
        self.cursor = before;
        self.cursor
            .eat(text.get(..end.unwrap_or(text.len())).unwrap_or_default());
        self.unclosed.push(self.cursor.position());
        self.error_at(SpecRule::LEX_16, self.cursor.position(), NOT_CLOSED);
    }

    /// Whether `after`, which ends its line, only closes brackets that are open, and maybe goes on
    /// with a `,` or the start of a block.
    fn closes_code(&self, after: &str) -> bool {
        let mut open = self.brackets.iter().rev();
        let line = self.line_start();
        let after = match after.strip_suffix(" {") {
            Some(after) => after.trim_end(),
            None => after.trim_end_matches([',', ';', ' ']),
        };
        let mut closers = after.chars().filter(|ch| !matches!(ch, ' ' | ','));
        closers.all(|ch| {
            // A block over several lines ends on a line of its own.
            let is_near = |bracket: &Bracket| ch != '}' || bracket.start >= line;
            let last = open.next();
            last.is_some_and(|bracket| bracket.close == ch && is_near(bracket))
        })
    }

    fn string_text(&mut self, others: OtherEscapes) {
        while let Some(next) = self.cursor.peek() {
            match next {
                '"' | '\n' => break,
                '$' if self.cursor.rest().starts_with("${") => break,
                '\\' => self.escape('"', others),
                _ => {
                    self.cursor.next();
                }
            }
        }
    }

    fn raw_string_text(&mut self) {
        let mut line_is_blank = false;
        while let Some(next) = self.cursor.peek() {
            let rest = self.cursor.rest();
            if rest.starts_with("${") {
                return;
            }
            if rest.starts_with("\"\"\"") {
                if !line_is_blank {
                    self.error_at(SpecRule::LEX_17, self.cursor.position(), CLOSING_LINE);
                }
                return;
            }
            if !self.cursor.eat("$${") {
                self.cursor.next();
            }
            line_is_blank = next == '\n' || line_is_blank && next.is_whitespace();
        }
    }
}

/// Whether the text after a `\` makes it one of the escapes of LEX-16, or a wrong `\u{...}`.
fn begins_escape(after: &str, quote: char) -> bool {
    let escapes = ['n', 'r', 't', '\\', '$', quote];
    after.starts_with(escapes) || after.starts_with("u{")
}

/// Whether the code after a `"` shows that it ends a string. Otherwise it is the first text of one.
fn follows_string(after: &str) -> bool {
    const JOINED: &[char] = &[')', ']', '}', ',', ';', '.', '?'];
    const SPACED: &[char] = &['{', '}', ')', '=', '!', '|', '&', '+', '<', '>', '/'];
    let spaced = after.trim_start_matches(' ');
    after.trim().is_empty()
        || after.starts_with(JOINED)
        || spaced.len() < after.len() && spaced.starts_with(SPACED)
}

/// Where the `"` is in `rest` that ends a text over several lines, if `rest`, which begins with the
/// end of a line, goes on with one. If only the quote of the first line was forgotten, the next `"`
/// without a partner begins another string.
fn quote_after_lines(rest: &str) -> Option<usize> {
    let mut start = 0;
    for line in rest.split_inclusive('\n') {
        let mut quotes = 0_usize;
        let mut first = None;
        let mut is_escaped = false;
        for (at, ch) in line.char_indices() {
            if ch == '"' && !is_escaped {
                quotes += 1;
                first = first.or(Some(at));
            }
            is_escaped = ch == '\\' && !is_escaped;
        }
        if let Some(first) = first.filter(|_| quotes % 2 == 1) {
            let after = line.get(first + 1..).unwrap_or_default();
            return follows_string(after).then_some(start + first);
        }
        start += line.len();
    }
    None
}
