//! Reads the description of APIs back from its text, as `api.lock` holds it (PRG-26).

use std::fmt::{self, Display, Formatter};

use crate::surface::wire::{
    self, Answer, Api, Apis, Call, Checked, Declared, Field, Payload, Place, Record, Shape, Sum,
    Ty, Variant,
};

/// Why the text of a description cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadError {
    /// The number of the line, from 1.
    pub line: usize,
    /// What is wrong with it.
    pub problem: ReadProblem,
}

/// What is wrong with a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadProblem {
    /// It is not `api`, `call`, `read`, `type`, a comment, or empty.
    Unknown,
    /// A `call` or a `type` before the first `api`.
    OutsideApi,
    /// The rest of the line does not have the form of its kind.
    Form,
}

impl Display for ReadError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let what = match self.problem {
            ReadProblem::Unknown => "is not `api`, `call`, `read`, or `type`",
            ReadProblem::OutsideApi => "comes before the first `api`",
            ReadProblem::Form => "does not have the form of the description",
        };
        write!(f, "line {} {what}", self.line)
    }
}

impl Apis {
    /// Reads a description as `Display` writes it. Lines that start with `#` are comments.
    ///
    /// # Errors
    /// The first line that cannot be read.
    pub fn read(text: &str) -> Result<Self, ReadError> {
        let mut apis = Self::default();
        let mut current: Option<(String, Api)> = None;
        for (index, line) in text.lines().enumerate() {
            let error = |problem| ReadError {
                line: index + 1,
                problem,
            };
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(rest) = line.strip_prefix("api ") {
                apis.apis.extend(current.take());
                current = Some(api_line(rest).ok_or(error(ReadProblem::Form))?);
                continue;
            }
            let Some((_, api)) = current.as_mut() else {
                return Err(error(ReadProblem::OutsideApi));
            };
            let call = line.strip_prefix("  call ").map(|rest| (rest, false));
            let read = line.strip_prefix("  read ").map(|rest| (rest, true));
            let read = if let Some((rest, only_reads)) = call.or(read) {
                call_line(rest).map(|(name, call)| {
                    api.calls.insert(name, Call { only_reads, ..call });
                })
            } else if let Some(rest) = line.strip_prefix("  type ") {
                type_line(rest).map(|(name, declared)| {
                    api.types.insert(name, declared);
                })
            } else {
                return Err(error(ReadProblem::Unknown));
            };
            read.ok_or(error(ReadProblem::Form))?;
        }
        apis.apis.extend(current);
        Ok(apis)
    }
}

/// `lib.Notes at "/api/notes" version "1"`, or with `?` for both.
fn api_line(text: &str) -> Option<(String, Api)> {
    let mut cursor = Cursor::new(text);
    let name = cursor.word()?;
    cursor.keyword("at")?;
    let place = if cursor.eat("?") {
        cursor.keyword("version")?;
        cursor.eat("?").then_some(())?;
        None
    } else {
        let path = cursor.quoted()?;
        cursor.keyword("version")?;
        let version = cursor.quoted()?;
        Some(Place { path, version })
    };
    cursor.end()?;
    let api = Api {
        place,
        ..Api::default()
    };
    Some((name, api))
}

/// `add(input: lib.NoteInput) -> lib.NoteView fails lib.NoteProblem`
fn call_line(text: &str) -> Option<(String, Call)> {
    let mut cursor = Cursor::new(text);
    let name = cursor.word()?;
    cursor.eat("(").then_some(())?;
    let parameters = cursor.fields(')')?;
    cursor.eat("->").then_some(())?;
    let answer = if cursor.keyword("stream").is_some() {
        Answer::Stream
    } else {
        Answer::One
    };
    let result = cursor.ty()?;
    let failure = if cursor.keyword("fails").is_some() {
        Some(cursor.ty()?)
    } else {
        None
    };
    cursor.end()?;
    let call = Call {
        only_reads: false,
        parameters,
        answer,
        result,
        failure,
    };
    Some((name, call))
}

/// `lib.Page[_] = { items: Array[#0] }`
fn type_line(text: &str) -> Option<(String, Declared)> {
    let (head, shape) = text.split_once(" = ")?;
    let mut cursor = Cursor::new(head);
    let name = cursor.word()?;
    let mut generics = 0;
    if cursor.eat("[") {
        loop {
            cursor.eat("_").then_some(())?;
            generics += 1;
            if cursor.eat("]") {
                break;
            }
            cursor.eat(",").then_some(())?;
        }
    }
    cursor.end()?;
    let shape = shape_text(shape)?;
    Some((name, Declared { generics, shape }))
}

fn shape_text(text: &str) -> Option<Shape> {
    if let Some(hash) = text.strip_prefix("written by hand ") {
        return Some(Shape::ByHand(word_alone(hash)?));
    }
    if let Some((inner, check)) = text.rsplit_once(" checked by ") {
        let (function, hash) = check.split_once(' ')?;
        let checked = Checked {
            inner: shape_text(inner)?,
            function: word_alone(function)?,
            hash: word_alone(hash)?,
        };
        return Some(Shape::Checked(Box::new(checked)));
    }
    let after_ignored = text.strip_prefix(wire::IGNORED);
    let ignores_unknown = after_ignored.is_some();
    let mut cursor = Cursor::new(after_ignored.unwrap_or(text));
    let shape = if cursor.eat("{") {
        Shape::Record(Record {
            ignores_unknown,
            fields: cursor.fields('}')?,
        })
    } else if let Some(()) = cursor.keyword("tag") {
        Shape::Sum(Sum {
            ignores_unknown,
            tag: Some(cursor.quoted()?),
            variants: cursor.variants()?,
        })
    } else if cursor.rest().starts_with('|') {
        Shape::Sum(Sum {
            ignores_unknown,
            tag: None,
            variants: cursor.variants()?,
        })
    } else {
        Shape::Alias(cursor.ty()?)
    };
    cursor.end()?;
    Some(shape)
}

fn word_alone(text: &str) -> Option<String> {
    let mut cursor = Cursor::new(text);
    let word = cursor.word()?;
    cursor.end()?;
    Some(word)
}

/// A place in a line.
struct Cursor<'text> {
    text: &'text str,
    at: usize,
}

impl<'text> Cursor<'text> {
    fn new(text: &'text str) -> Self {
        Self { text, at: 0 }
    }

    fn rest(&mut self) -> &'text str {
        let rest = self.text.get(self.at..).unwrap_or_default();
        let trimmed = rest.trim_start();
        self.at += rest.len() - trimmed.len();
        trimmed
    }

    /// Takes `expected` if the text goes on with it, after spaces.
    fn eat(&mut self, expected: &str) -> bool {
        let found = self.rest().starts_with(expected);
        if found {
            self.at += expected.len();
        }
        found
    }

    /// Takes a word that is followed by a space or the end.
    fn keyword(&mut self, expected: &str) -> Option<()> {
        let rest = self.rest().strip_prefix(expected)?;
        if !rest.is_empty() && !rest.starts_with(' ') {
            return None;
        }
        self.at += expected.len();
        Some(())
    }

    fn end(&mut self) -> Option<()> {
        self.rest().is_empty().then_some(())
    }

    /// A name, such as `lib.NoteView`, `@shop_api.Item`, or `i32`.
    fn word(&mut self) -> Option<String> {
        let rest = self.rest();
        let length = rest.find(|character| !wire::is_in_name(character));
        let word = rest.get(..length.unwrap_or(rest.len()))?;
        if word.is_empty() {
            return None;
        }
        self.at += word.len();
        Some(word.to_owned())
    }

    /// The name of a field or a variant, which is in quotes if it is not one word.
    fn name(&mut self) -> Option<String> {
        if self.rest().starts_with('"') {
            self.quoted()
        } else {
            self.word()
        }
    }

    fn quoted(&mut self) -> Option<String> {
        self.eat("\"").then_some(())?;
        let mut text = String::new();
        let mut characters = self.text.get(self.at..)?.char_indices();
        while let Some((index, character)) = characters.next() {
            match character {
                '"' => {
                    self.at += index + 1;
                    return Some(text);
                }
                '\\' => text.push(characters.next()?.1),
                other => text.push(other),
            }
        }
        None
    }

    fn ty(&mut self) -> Option<Ty> {
        if self.eat("#") {
            let digits = self.word()?;
            return digits.parse().ok().map(Ty::Param);
        }
        if self.eat("(") {
            return Some(Ty::Tuple(self.types(')')?));
        }
        let name = self.word()?;
        let arguments = if self.rest().starts_with('[') {
            self.at += 1;
            self.types(']')?
        } else {
            Vec::new()
        };
        Some(Ty::Named { name, arguments })
    }

    /// Types separated by `,` up to `close`.
    fn types(&mut self, close: char) -> Option<Vec<Ty>> {
        let mut types = Vec::new();
        while !self.eat_char(close) {
            if !types.is_empty() {
                self.eat(",").then_some(())?;
            }
            types.push(self.ty()?);
        }
        Some(types)
    }

    /// Fields separated by `,` up to `close`.
    fn fields(&mut self, close: char) -> Option<Vec<Field>> {
        let mut fields = Vec::new();
        while !self.eat_char(close) {
            if !fields.is_empty() {
                self.eat(",").then_some(())?;
            }
            let name = self.name()?;
            let may_be_missing = self.eat("?");
            self.eat(":").then_some(())?;
            let ty = self.ty()?;
            fields.push(Field {
                name,
                ty,
                may_be_missing,
            });
        }
        Some(fields)
    }

    /// `| A | B { x: i32 }`, or with `| *` at the end for all other names
    fn variants(&mut self) -> Option<Vec<Variant>> {
        let mut variants = Vec::new();
        while self.eat("|") {
            if self.eat("*") {
                variants.push(Variant {
                    name: String::new(),
                    payload: Payload::OtherNames,
                });
                continue;
            }
            let name = self.name()?;
            let payload = if self.eat("{") {
                Payload::Labeled(self.fields('}')?)
            } else {
                Payload::Nothing
            };
            variants.push(Variant { name, payload });
        }
        (!variants.is_empty()).then_some(variants)
    }

    fn eat_char(&mut self, character: char) -> bool {
        let mut buffer = [0; 4];
        self.eat(character.encode_utf8(&mut buffer))
    }
}
