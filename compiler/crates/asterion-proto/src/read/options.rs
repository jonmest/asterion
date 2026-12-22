//! The options in a `.proto` file. Most are for other tools: they are read and left out.

use super::parser::{DEEPEST, Parser};
use super::tokens::Token;
use super::tree::{Features, Options, Presence};
use crate::problem::{Problem, ProblemKind};

/// The value of an option.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Value {
    Word(String),
    /// A number, with its sign.
    Number(String),
    Text(String),
    /// A value with names and values inside.
    Inside(Vec<Entry>),
}

/// An option, or a part of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Entry {
    pub(super) name: String,
    pub(super) value: Value,
}

impl Value {
    pub(super) fn is(&self, word: &str) -> bool {
        matches!(self, Value::Word(found) if found == word)
    }
}

/// Reads an option after the word `option`, with its `;`.
pub(super) fn statement(parser: &mut Parser<'_>) -> Result<Entry, Problem> {
    let option = entry(parser)?;
    parser.semicolon()?;
    Ok(option)
}

/// Reads the options in `[ ]` after a field or a value, if there are any.
pub(super) fn list(parser: &mut Parser<'_>) -> Result<Vec<Entry>, Problem> {
    let mut options = Vec::new();
    if !parser.takes('[') {
        return Ok(options);
    }
    loop {
        options.push(entry(parser)?);
        if parser.takes(']') {
            return Ok(options);
        }
        parser.needs(',', "`,` or `]`")?;
    }
}

fn entry(parser: &mut Parser<'_>) -> Result<Entry, Problem> {
    let mut name = part(parser)?;
    while parser.takes('.') {
        name.push('.');
        name.push_str(&part(parser)?);
    }
    parser.needs('=', "`=`")?;
    let value = value(parser, DEEPEST)?;
    Ok(Entry { name, value })
}

/// A part of the name of an option. One in parentheses is that of an extension.
fn part(parser: &mut Parser<'_>) -> Result<String, Problem> {
    if !parser.takes('(') {
        return parser.word("the name of an option");
    }
    let name = parser.path_name()?;
    parser.needs(')', "`)`")?;
    Ok(format!("({name})"))
}

fn value(parser: &mut Parser<'_>, left: usize) -> Result<Value, Problem> {
    if left == 0 {
        return Err(parser.problem(parser.line(), ProblemKind::Deep));
    }
    if parser.takes('{') {
        return Ok(Value::Inside(inside(parser, '}', left - 1)?));
    }
    if parser.takes('<') {
        return Ok(Value::Inside(inside(parser, '>', left - 1)?));
    }
    if parser.takes('[') {
        while !parser.takes(']') {
            value(parser, left - 1)?;
            parser.takes(',');
        }
        return Ok(Value::Inside(Vec::new()));
    }
    let is_negative = parser.takes('-');
    if !is_negative {
        parser.takes('+');
    }
    let sign = if is_negative { "-" } else { "" };
    match parser.peek().clone() {
        Token::Text(_) => Ok(Value::Text(parser.text()?)),
        Token::Word(word) => {
            parser.take();
            // The number `inf` can have a sign.
            Ok(if is_negative {
                Value::Number(format!("-{word}"))
            } else {
                Value::Word(word)
            })
        }
        Token::Whole(number) => {
            parser.take();
            Ok(Value::Number(format!("{sign}{number}")))
        }
        Token::Number(number) => {
            parser.take();
            Ok(Value::Number(format!("{sign}{number}")))
        }
        Token::Mark(_) | Token::End => Err(parser.expected("a value")),
    }
}

/// The parts of a value in braces: names with values, with `:` between them or not.
fn inside(parser: &mut Parser<'_>, end: char, left: usize) -> Result<Vec<Entry>, Problem> {
    let mut entries = Vec::new();
    while !parser.takes(end) {
        let name = if parser.takes('[') {
            // The name of an extension, or of a type with the place where it is described.
            while !parser.takes(']') {
                if *parser.peek() == Token::End {
                    return Err(parser.expected("`]`"));
                }
                parser.take();
            }
            String::new()
        } else {
            parser.word("a name or the end of the value")?
        };
        parser.takes(':');
        let value = value(parser, left)?;
        entries.push(Entry { name, value });
        if !parser.takes(',') {
            parser.takes(';');
        }
    }
    Ok(entries)
}

/// The features that options choose, and those before for the others.
pub(super) fn features(options: &[Entry], before: Features) -> Features {
    let mut features = before;
    for Entry { name, value } in options {
        if let Some(name) = name.strip_prefix("features.") {
            features = feature(features, name, value);
        } else if let (true, Value::Inside(entries)) = (name == "features", value) {
            for Entry { name, value } in entries {
                features = feature(features, name, value);
            }
        }
    }
    features
}

fn feature(before: Features, name: &str, value: &Value) -> Features {
    let mut features = before;
    match name {
        "field_presence" => features.presence = Presence::named(value).or(before.presence),
        "repeated_field_encoding" => features.is_packed = Some(value.is("PACKED")),
        "message_encoding" => features.is_delimited = Some(value.is("DELIMITED")),
        _ => {}
    }
    features
}

/// The options of a field that mean something here.
pub(super) fn of_field(entries: &[Entry]) -> Options {
    let mut options = Options {
        features: features(entries, Features::default()),
        ..Options::default()
    };
    for Entry { name, value } in entries {
        match (name.as_str(), value) {
            ("deprecated", value) => options.is_deprecated = value.is("true"),
            ("packed", value) => options.features.is_packed = Some(value.is("true")),
            ("json_name", Value::Text(name)) => options.json_name = Some(name.clone()),
            ("default", Value::Word(text) | Value::Number(text) | Value::Text(text)) => {
                options.default = Some(text.clone());
            }
            _ => {}
        }
    }
    options
}
