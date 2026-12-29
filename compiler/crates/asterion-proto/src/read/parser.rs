//! Reads the tree of a `.proto` file: what is at its top, and the services. Options that mean
//! nothing here are read and left out, as those that other tools have for themselves.

use std::mem;
use std::vec::IntoIter;

use super::options::{self, Entry, Value};
use super::tokens::{self, Placed, Token};
use super::tree::{
    Enum, EnumValue, Features, File, Import, Method, Presence, Service, Side, Syntax,
};
use crate::problem::{Problem, ProblemKind};

/// How deep messages can be inside of each other in a file.
pub(super) const DEEPEST: usize = 32;

/// The largest number of a field.
const LAST_NUMBER: u32 = 536_870_911;

/// Reads one file.
pub(super) struct Parser<'path> {
    path: &'path str,
    rest: IntoIter<Placed>,
    next: Placed,
    pub(super) syntax: Syntax,
}

/// The tree of a file.
pub(crate) fn read(path: &str, text: &str) -> Result<File, Problem> {
    let mut rest = tokens::read(path, text)?.into_iter();
    let next = rest.next().unwrap_or(END);
    let mut parser = Parser {
        path,
        rest,
        next,
        syntax: Syntax::Proto2,
    };
    parser.file()
}

/// What comes after the last token.
const END: Placed = Placed {
    token: Token::End,
    line: 0,
    comment: Vec::new(),
};

impl Parser<'_> {
    /// Takes the next token.
    pub(super) fn take(&mut self) -> Placed {
        let line = self.next.line;
        let after = self.rest.next().unwrap_or(Placed { line, ..END });
        mem::replace(&mut self.next, after)
    }

    pub(super) fn peek(&self) -> &Token {
        &self.next.token
    }

    pub(super) fn line(&self) -> u32 {
        self.next.line
    }

    /// The comment before the next token.
    pub(super) fn comment(&self) -> Vec<String> {
        self.next.comment.clone()
    }

    pub(super) fn problem(&self, line: u32, kind: ProblemKind) -> Problem {
        Problem {
            path: self.path.to_owned(),
            line,
            kind,
        }
    }

    /// The problem that something else stands here than what is wanted.
    pub(super) fn expected(&self, wanted: &'static str) -> Problem {
        let found = match &self.next.token {
            Token::Word(word) => format!("`{word}`"),
            Token::Whole(number) => format!("`{number}`"),
            Token::Number(number) => format!("`{number}`"),
            Token::Text(_) => "a text".to_owned(),
            Token::Mark(mark) => format!("`{mark}`"),
            Token::End => "the end of the file".to_owned(),
        };
        self.problem(self.next.line, ProblemKind::Expected { wanted, found })
    }

    /// Takes the next token if it is this character.
    pub(super) fn takes(&mut self, mark: char) -> bool {
        let is_here = self.next.token == Token::Mark(mark);
        if is_here {
            self.take();
        }
        is_here
    }

    pub(super) fn needs(&mut self, mark: char, wanted: &'static str) -> Result<(), Problem> {
        if self.takes(mark) {
            Ok(())
        } else {
            Err(self.expected(wanted))
        }
    }

    /// Takes the next token if it is this word.
    pub(super) fn takes_word(&mut self, word: &str) -> bool {
        let is_here = matches!(&self.next.token, Token::Word(found) if found == word);
        if is_here {
            self.take();
        }
        is_here
    }

    pub(super) fn word(&mut self, wanted: &'static str) -> Result<String, Problem> {
        if let Token::Word(word) = &self.next.token {
            let word = word.clone();
            self.take();
            Ok(word)
        } else {
            Err(self.expected(wanted))
        }
    }

    pub(super) fn text(&mut self) -> Result<String, Problem> {
        let mut text = String::new();
        let mut is_there = false;
        // Texts one after the other are one text.
        while let Token::Text(part) = &self.next.token {
            text.push_str(part);
            is_there = true;
            self.take();
        }
        if is_there {
            Ok(text)
        } else {
            Err(self.expected("a text"))
        }
    }

    /// A name with dots, such as `shop.v1.Order` or `.shop.v1.Order`.
    pub(super) fn path_name(&mut self) -> Result<String, Problem> {
        let mut name = String::new();
        if self.takes('.') {
            name.push('.');
        }
        name.push_str(&self.word("a name")?);
        while self.takes('.') {
            name.push('.');
            name.push_str(&self.word("a name")?);
        }
        Ok(name)
    }

    fn file(&mut self) -> Result<File, Problem> {
        let mut file = File {
            path: self.path.to_owned(),
            syntax: Syntax::Proto2,
            package: String::new(),
            imports: Vec::new(),
            messages: Vec::new(),
            enums: Vec::new(),
            extensions: Vec::new(),
            services: Vec::new(),
            features: Features::default(),
        };
        while *self.peek() != Token::End {
            if self.takes(';') {
                continue;
            }
            let comment = self.comment();
            let line = self.line();
            let word = self.word("`message`, `enum`, `service`, or `import`")?;
            match word.as_str() {
                "syntax" | "edition" => {
                    self.syntax = self.syntax(&word)?;
                    file.syntax = self.syntax;
                }
                "import" => file.imports.push(self.import()?),
                "package" => {
                    file.package = self.path_name()?;
                    self.semicolon()?;
                }
                "option" => {
                    let option = options::statement(self)?;
                    file.features = options::features(&[option], file.features);
                }
                "message" => file.messages.push(self.message(comment, DEEPEST)?),
                "enum" => file.enums.push(self.enumeration(comment)?),
                "extend" => file.extensions.extend(self.extend(DEEPEST)?),
                "service" => file.services.push(self.service(comment)?),
                // Who can use what follows, which only `protoc` checks.
                "export" | "local" => {}
                _ => {
                    let wanted = "`message`, `enum`, `service`, or `import`";
                    let found = format!("`{word}`");
                    return Err(self.problem(line, ProblemKind::Expected { wanted, found }));
                }
            }
        }
        Ok(file)
    }

    pub(super) fn semicolon(&mut self) -> Result<(), Problem> {
        self.needs(';', "`;`")
    }

    fn syntax(&mut self, word: &str) -> Result<Syntax, Problem> {
        let line = self.line();
        self.needs('=', "`=`")?;
        let name = self.text()?;
        self.semicolon()?;
        match (word, name.as_str()) {
            ("syntax", "proto2") => Ok(Syntax::Proto2),
            ("syntax", "proto3") => Ok(Syntax::Proto3),
            ("edition", "2023") => Ok(Syntax::Edition(2023)),
            ("edition", "2024") => Ok(Syntax::Edition(2024)),
            _ => Err(self.problem(line, ProblemKind::Syntax(name))),
        }
    }

    fn import(&mut self) -> Result<Import, Problem> {
        let line = self.line();
        let is_public = self.takes_word("public");
        // A weak import, or one for options, is used like another one.
        if !is_public && !self.takes_word("weak") {
            self.takes_word("option");
        }
        let path = self.text()?;
        self.semicolon()?;
        Ok(Import {
            path,
            line,
            is_public,
        })
    }

    /// A whole number, with a `-` before it or not.
    pub(super) fn whole(&mut self) -> Result<i64, Problem> {
        let is_negative = self.takes('-');
        if let Token::Whole(number) = *self.peek()
            && let Ok(number) = i64::try_from(number)
        {
            self.take();
            return Ok(if is_negative { -number } else { number });
        }
        Err(self.expected("a whole number"))
    }

    /// The number of a field.
    pub(super) fn field_number(&mut self) -> Result<u32, Problem> {
        let line = self.line();
        let number = u32::try_from(self.whole()?).unwrap_or(0);
        if (1..=LAST_NUMBER).contains(&number) && !(19_000..=19_999).contains(&number) {
            Ok(number)
        } else {
            Err(self.problem(line, ProblemKind::Number(number)))
        }
    }

    pub(super) fn enumeration(&mut self, comment: Vec<String>) -> Result<Enum, Problem> {
        let line = self.line();
        let mut made = Enum {
            name: self.word("the name of an enum")?,
            line,
            comment,
            values: Vec::new(),
            has_aliases: false,
        };
        self.needs('{', "`{`")?;
        while !self.takes('}') {
            if self.takes(';') {
                continue;
            }
            if self.takes_word("option") {
                let Entry { name, value } = options::statement(self)?;
                made.has_aliases |= name == "allow_alias" && value.is("true");
            } else if self.takes_word("reserved") {
                self.skip_statement()?;
            } else {
                made.values.push(self.enum_value()?);
            }
        }
        let starts_at_zero = made.values.first().is_some_and(|value| value.number == 0);
        if made.values.is_empty() || self.syntax != Syntax::Proto2 && !starts_at_zero {
            return Err(self.problem(line, ProblemKind::FirstValue(made.name)));
        }
        Ok(made)
    }

    fn enum_value(&mut self) -> Result<EnumValue, Problem> {
        let comment = self.comment();
        let name = self.word("the name of a value")?;
        self.needs('=', "`=`")?;
        let Ok(number) = i32::try_from(self.whole()?) else {
            return Err(self.expected("a number with at most 32 bits before this"));
        };
        options::list(self)?;
        self.semicolon()?;
        Ok(EnumValue {
            name,
            number,
            comment,
        })
    }

    /// Leaves out what is before the next `;`, such as the numbers after `reserved`.
    pub(super) fn skip_statement(&mut self) -> Result<(), Problem> {
        while !self.takes(';') {
            if *self.peek() == Token::End || *self.peek() == Token::Mark('}') {
                return Err(self.expected("`;`"));
            }
            self.take();
        }
        Ok(())
    }

    fn service(&mut self, comment: Vec<String>) -> Result<Service, Problem> {
        let line = self.line();
        let name = self.word("the name of a service")?;
        self.needs('{', "`{`")?;
        let mut methods = Vec::new();
        while !self.takes('}') {
            let comment = self.comment();
            if self.takes(';') {
                continue;
            }
            if self.takes_word("option") {
                options::statement(self)?;
            } else if self.takes_word("rpc") {
                methods.push(self.method(comment)?);
            } else {
                return Err(self.expected("`rpc` or `}`"));
            }
        }
        Ok(Service {
            name,
            line,
            comment,
            methods,
        })
    }

    fn method(&mut self, comment: Vec<String>) -> Result<Method, Problem> {
        let line = self.line();
        let name = self.word("the name of a method")?;
        let request = self.side()?;
        if !self.takes_word("returns") {
            return Err(self.expected("`returns`"));
        }
        let answer = self.side()?;
        let mut is_deprecated = false;
        if self.takes('{') {
            while !self.takes('}') {
                if self.takes(';') {
                    continue;
                }
                if !self.takes_word("option") {
                    return Err(self.expected("`option` or `}`"));
                }
                let Entry { name, value } = options::statement(self)?;
                is_deprecated |= name == "deprecated" && value.is("true");
            }
        } else {
            self.semicolon()?;
        }
        Ok(Method {
            name,
            line,
            comment,
            request,
            answer,
            is_deprecated,
        })
    }

    fn side(&mut self) -> Result<Side, Problem> {
        self.needs('(', "`(`")?;
        let is_stream = self.takes_word("stream");
        // A message can have the name `stream` itself.
        let message = if is_stream && *self.peek() == Token::Mark(')') {
            "stream".to_owned()
        } else {
            self.path_name()?
        };
        self.needs(')', "`)`")?;
        Ok(Side {
            is_stream: is_stream && message != "stream",
            message,
        })
    }
}

impl Presence {
    /// The presence with this name in the features of an edition.
    pub(super) fn named(value: &Value) -> Option<Presence> {
        let Value::Word(name) = value else {
            return None;
        };
        match name.as_str() {
            "EXPLICIT" => Some(Presence::Explicit),
            "IMPLICIT" => Some(Presence::Implicit),
            "LEGACY_REQUIRED" => Some(Presence::Required),
            _ => None,
        }
    }
}
