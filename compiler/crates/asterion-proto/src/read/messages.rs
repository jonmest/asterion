//! Reads the messages of a `.proto` file and their fields.

use super::options;
use super::parser::Parser;
use super::tokens::Token;
use super::tree::{Choice, Extension, Field, Kind, Label, Message, Options, Plain};
use crate::problem::{Problem, ProblemKind};

impl Parser<'_> {
    /// Reads a message after the word `message`. `left` says how many more can be inside of each
    /// other.
    pub(super) fn message(
        &mut self,
        comment: Vec<String>,
        left: usize,
    ) -> Result<Message, Problem> {
        let line = self.line();
        let mut message = Message {
            name: self.word("the name of a message")?,
            line,
            comment,
            ..Message::default()
        };
        self.body(&mut message, left)?;
        Ok(message)
    }

    /// Reads the fields of a message, and what else is in its braces.
    fn body(&mut self, message: &mut Message, left: usize) -> Result<(), Problem> {
        if left == 0 {
            return Err(self.problem(self.line(), ProblemKind::Deep));
        }
        self.needs('{', "`{`")?;
        while !self.takes('}') {
            if self.takes(';') || self.takes_word("export") || self.takes_word("local") {
                continue;
            }
            let comment = self.comment();
            if self.takes_word("message") {
                let inside = self.message(comment, left - 1)?;
                message.messages.push(inside);
            } else if self.takes_word("enum") {
                let inside = self.enumeration(comment)?;
                message.enums.push(inside);
            } else if self.takes_word("option") {
                options::statement(self)?;
            } else if self.takes_word("oneof") {
                self.choice(message, comment, left)?;
            } else if self.takes_word("extend") {
                let extensions = self.extend(left - 1)?;
                message.extensions.extend(extensions);
            } else if self.takes_word("reserved") || self.takes_word("extensions") {
                self.numbers()?;
            } else {
                let label = self.label();
                self.field(message, comment, (label, None), left)?;
            }
        }
        Ok(())
    }

    /// Leaves out the numbers after `reserved` or `extensions`, with their options.
    fn numbers(&mut self) -> Result<(), Problem> {
        while !matches!(self.peek(), Token::Mark(';' | '[' | '}' | '{') | Token::End) {
            self.take();
        }
        options::list(self)?;
        self.semicolon()
    }

    fn label(&mut self) -> Label {
        for (word, label) in [
            ("optional", Label::Optional),
            ("required", Label::Required),
            ("repeated", Label::Repeated),
        ] {
            if self.takes_word(word) {
                return label;
            }
        }
        Label::None
    }

    fn choice(
        &mut self,
        message: &mut Message,
        comment: Vec<String>,
        left: usize,
    ) -> Result<(), Problem> {
        let name = self.word("the name of a oneof")?;
        let place = message.choices.len();
        message.choices.push(Choice { name, comment });
        self.needs('{', "`{`")?;
        while !self.takes('}') {
            if self.takes(';') {
                continue;
            }
            let comment = self.comment();
            if self.takes_word("option") {
                options::statement(self)?;
            } else {
                self.field(message, comment, (Label::None, Some(place)), left)?;
            }
        }
        Ok(())
    }

    /// Reads a field after its label, `place.0`. `place.1` is the `oneof` that it is in.
    fn field(
        &mut self,
        message: &mut Message,
        comment: Vec<String>,
        place: (Label, Option<usize>),
        left: usize,
    ) -> Result<(), Problem> {
        let (mut label, choice) = place;
        let line = self.line();
        let written = self.path_name()?;
        let is_map = written == "map" && self.takes('<');
        let mut kind = match Plain::named(&written) {
            Some(plain) => Kind::Plain(plain),
            None => Kind::Written(written.clone()),
        };
        let mut entry = None;
        if is_map {
            let key_line = self.line();
            let key = self.path_name()?;
            self.needs(',', "`,`")?;
            let value = self.path_name()?;
            self.needs('>', "`>`")?;
            entry = Some((key_line, key, value));
        }
        let mut name = self.word("the name of a field")?;
        self.needs('=', "`=`")?;
        let number = self.field_number()?;
        let options = options::of_field(&options::list(self)?);
        if let Some((line, key, value)) = entry {
            let entry = self.map_entry(&name, line, (&key, &value))?;
            kind = Kind::Written(entry.name.clone());
            label = Label::Repeated;
            message.messages.push(entry);
        }
        if written == "group" && *self.peek() == Token::Mark('{') {
            let mut group = Message {
                name: name.clone(),
                line,
                comment: comment.clone(),
                ..Message::default()
            };
            self.body(&mut group, left - 1)?;
            message.messages.push(group);
            kind = Kind::Group(name.clone());
            name = name.to_ascii_lowercase();
        } else {
            self.semicolon()?;
        }
        message.fields.push(Field {
            name,
            line,
            comment,
            number,
            label,
            kind,
            choice,
            options,
        });
        Ok(())
    }

    /// The message that each entry of a map is, for a field with this name. `types` are the types
    /// of the key and of the value.
    fn map_entry(&self, field: &str, line: u32, types: (&str, &str)) -> Result<Message, Problem> {
        let (key, value) = types;
        let is_key = Plain::named(key).is_some_and(Plain::can_be_key);
        if !is_key {
            return Err(self.problem(line, ProblemKind::Key(key.to_owned())));
        }
        let part = |name: &str, number, written: &str| Field {
            name: name.to_owned(),
            line,
            comment: Vec::new(),
            number,
            label: Label::None,
            kind: match Plain::named(written) {
                Some(plain) => Kind::Plain(plain),
                None => Kind::Written(written.to_owned()),
            },
            choice: None,
            options: Options::default(),
        };
        let mut name = String::new();
        for word in field.split('_') {
            let mut letters = word.chars();
            name.extend(letters.next().map(|first| first.to_ascii_uppercase()));
            name.extend(letters);
        }
        Ok(Message {
            name: format!("{name}Entry"),
            line,
            fields: vec![part("key", 1, key), part("value", 2, value)],
            is_entry: true,
            ..Message::default()
        })
    }

    /// Reads the fields that a file adds to a message, after the word `extend`.
    pub(super) fn extend(&mut self, left: usize) -> Result<Vec<Extension>, Problem> {
        let of = self.path_name()?;
        let mut added = Message::default();
        self.body(&mut added, left)?;
        let extension = |field| Extension {
            of: of.clone(),
            field,
        };
        Ok(added.fields.into_iter().map(extension).collect())
    }
}
