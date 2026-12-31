//! The tokens of a `.proto` file, with the comments before them.

use std::iter::Peekable;
use std::mem;
use std::str::Chars;

use crate::problem::{Problem, ProblemKind};

/// A piece of a `.proto` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// A word, which can be a keyword or a name.
    Word(String),
    /// A whole number.
    Whole(u64),
    /// Another number, which only options have.
    Number(String),
    /// A text, with its escapes read.
    Text(String),
    /// A character such as `{`.
    Mark(char),
    /// The end of the file.
    End,
}

/// A token with its line and the comment right before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Placed {
    pub(crate) token: Token,
    pub(crate) line: u32,
    /// The lines of the comment that belongs to what starts with the token.
    pub(crate) comment: Vec<String>,
}

/// Reads the tokens of a file.
struct Reader<'text> {
    path: &'text str,
    rest: Peekable<Chars<'text>>,
    line: u32,
    comment: Vec<String>,
    /// The line where the comment ended.
    comment_end: u32,
}

/// The tokens of a file. The last one is `End`.
pub(crate) fn read(path: &str, text: &str) -> Result<Vec<Placed>, Problem> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut reader = Reader {
        path,
        rest: text.chars().peekable(),
        line: 1,
        comment: Vec::new(),
        comment_end: 0,
    };
    let mut tokens = Vec::new();
    loop {
        reader.space(tokens.last().map(|last: &Placed| last.line))?;
        // A comment with an empty line after it belongs to nothing.
        if reader.comment_end + 1 < reader.line {
            reader.comment.clear();
        }
        let line = reader.line;
        let comment = mem::take(&mut reader.comment);
        let token = reader.token()?;
        let is_end = token == Token::End;
        tokens.push(Placed {
            token,
            line,
            comment,
        });
        if is_end {
            return Ok(tokens);
        }
    }
}

impl Reader<'_> {
    fn problem(&self, kind: ProblemKind) -> Problem {
        Problem {
            path: self.path.to_owned(),
            line: self.line,
            kind,
        }
    }

    fn next(&mut self) -> Option<char> {
        let next = self.rest.next();
        if next == Some('\n') {
            self.line += 1;
        }
        next
    }

    /// Reads what is between tokens. A comment on the line of the token before it, `after`, says
    /// something about that one, and is left out.
    fn space(&mut self, after: Option<u32>) -> Result<(), Problem> {
        while let Some(next) = self.rest.peek().copied() {
            if next.is_whitespace() || next == ';' && self.comment.is_empty() && after.is_none() {
                self.next();
                continue;
            }
            if next != '/' {
                return Ok(());
            }
            self.next();
            let start = self.line;
            if start > self.comment_end + 1 {
                self.comment.clear();
            }
            match self.next() {
                Some('/') => self.line_comment(),
                Some('*') => self.block_comment()?,
                _ => return Err(self.problem(ProblemKind::Character('/'))),
            }
            if after == Some(start) {
                self.comment.clear();
            }
        }
        Ok(())
    }

    fn line_comment(&mut self) {
        let mut text = String::new();
        self.comment_end = self.line;
        while let Some(next) = self.next() {
            if next == '\n' {
                break;
            }
            text.push(next);
        }
        let text = text.trim_start_matches('/');
        let text = text.strip_prefix(' ').unwrap_or(text);
        self.comment.push(text.trim_end().to_owned());
    }

    fn block_comment(&mut self) -> Result<(), Problem> {
        let mut text = String::new();
        while let Some(next) = self.next() {
            if next == '*' && self.rest.peek() == Some(&'/') {
                self.next();
                self.comment_end = self.line;
                let lines = text.lines();
                let lines = lines.map(|line| line.trim().trim_start_matches('*').trim().to_owned());
                self.comment.extend(lines);
                while self.comment.last().is_some_and(String::is_empty) {
                    self.comment.pop();
                }
                return Ok(());
            }
            text.push(next);
        }
        Err(self.problem(ProblemKind::Unread("a comment without `*/` at its end")))
    }

    fn token(&mut self) -> Result<Token, Problem> {
        let Some(next) = self.rest.peek().copied() else {
            return Ok(Token::End);
        };
        if next.is_ascii_alphabetic() || next == '_' {
            return Ok(Token::Word(self.word()));
        }
        if next.is_ascii_digit() {
            return self.number();
        }
        self.next();
        match next {
            '"' | '\'' => self.text(next),
            '{' | '}' | '[' | ']' | '(' | ')' | '<' | '>' | ';' | ',' | '.' | '=' | '-' | '+'
            | ':' | '/' => Ok(Token::Mark(next)),
            _ => Err(self.problem(ProblemKind::Character(next))),
        }
    }

    fn word(&mut self) -> String {
        let mut word = String::new();
        while let Some(next) = self.rest.peek().copied() {
            if !next.is_ascii_alphanumeric() && next != '_' {
                break;
            }
            word.push(next);
            self.next();
        }
        word
    }

    fn number(&mut self) -> Result<Token, Problem> {
        let mut text = String::new();
        while let Some(next) = self.rest.peek().copied() {
            let signed = matches!(next, '+' | '-') && text.ends_with(['e', 'E']);
            let signed = signed && !text.starts_with("0x") && !text.starts_with("0X");
            if !next.is_ascii_alphanumeric() && next != '.' && !signed {
                break;
            }
            text.push(next);
            self.next();
        }
        let hexadecimal = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
        let whole = if let Some(digits) = hexadecimal {
            u64::from_str_radix(digits, 16).ok()
        } else if text.len() > 1 && text.starts_with('0') && !text.contains(['.', 'e', 'E', 'f']) {
            u64::from_str_radix(&text, 8).ok()
        } else {
            text.parse().ok()
        };
        if let Some(whole) = whole {
            return Ok(Token::Whole(whole));
        }
        let is_number = hexadecimal.is_none()
            && text
                .trim_end_matches(['f', 'F'])
                .parse::<f64>()
                .is_ok_and(f64::is_finite);
        if is_number {
            Ok(Token::Number(text))
        } else {
            Err(self.problem(ProblemKind::Unread("a number")))
        }
    }

    fn text(&mut self, end: char) -> Result<Token, Problem> {
        let mut bytes: Vec<u8> = Vec::new();
        let unread = ProblemKind::Unread("a text");
        loop {
            match self.next() {
                None | Some('\n') => return Err(self.problem(unread)),
                Some(next) if next == end => break,
                Some('\\') => match self.escape() {
                    Some(escaped) => bytes.extend(escaped),
                    None => return Err(self.problem(unread)),
                },
                Some(next) => bytes.extend(next.to_string().bytes()),
            }
        }
        // Only the value of an option can have bytes that are no text, and nobody reads it.
        Ok(Token::Text(String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// The bytes that an escape in a text stands for.
    fn escape(&mut self) -> Option<Vec<u8>> {
        let next = self.next()?;
        let simple = match next {
            'a' => 7,
            'b' => 8,
            'f' => 12,
            'n' => 10,
            'r' => 13,
            't' => 9,
            'v' => 11,
            '\\' | '\'' | '"' | '?' => u8::try_from(next).ok()?,
            'x' | 'X' => return Some(vec![u8::try_from(self.digits(2, 16)?).ok()?]),
            'u' => return self.character(4),
            'U' => return self.character(8),
            '0'..='7' => {
                let first = next.to_digit(8)?;
                let more = self.digits_after(first, 2, 8);
                return Some(vec![u8::try_from(more).ok()?]);
            }
            _ => return None,
        };
        Some(vec![simple])
    }

    fn character(&mut self, count: usize) -> Option<Vec<u8>> {
        let found = char::from_u32(self.digits(count, 16)?)?;
        Some(found.to_string().into_bytes())
    }

    fn digits(&mut self, most: usize, radix: u32) -> Option<u32> {
        self.rest.peek()?.to_digit(radix)?;
        Some(self.digits_after(0, most, radix))
    }

    fn digits_after(&mut self, start: u32, most: usize, radix: u32) -> u32 {
        let mut value = start;
        for _ in 0..most {
            let Some(digit) = self.rest.peek().and_then(|next| next.to_digit(radix)) else {
                break;
            };
            value = value.saturating_mul(radix).saturating_add(digit);
            self.next();
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::{Token, read};

    fn tokens(text: &str) -> Vec<Token> {
        let read = read("a.proto", text).unwrap();
        read.into_iter().map(|placed| placed.token).collect()
    }

    // [PRG-74]
    #[test]
    fn a_file_is_read_as_tokens() {
        let word = |text: &str| Token::Word(text.to_owned());
        assert_eq!(
            tokens("int32 a_1 = 0x1F; // end\n/* x */ -1.5e3 010 'a\\x41\\n'"),
            vec![
                word("int32"),
                word("a_1"),
                Token::Mark('='),
                Token::Whole(31),
                Token::Mark(';'),
                Token::Mark('-'),
                Token::Number("1.5e3".to_owned()),
                Token::Whole(8),
                Token::Text("aA\n".to_owned()),
                Token::End,
            ]
        );
        for broken in ["\"a", "/* a", "$", "0x", "1.2.3"] {
            assert!(read("a.proto", broken).is_err(), "{broken}");
        }
    }

    // [PRG-74]
    #[test]
    fn a_comment_belongs_to_what_comes_right_after_it() {
        let text = "// away\n\n// one\n// two\na; // of a\n/* block\n * more */\nb";
        let comments: Vec<_> = read("a.proto", text)
            .unwrap()
            .into_iter()
            .map(|placed| placed.comment.join("|"))
            .collect();
        assert_eq!(comments, ["one|two", "", "block|more", ""]);
    }
}
