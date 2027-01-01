//! Notices as objects of the program: the `Notice` of `std/observe/inner/notices`, and `DebugParts` of
//! `std/debug`.

use std::fmt::{self, Display, Formatter};

use asterion_runtime_objects::objects;
use asterion_runtime_panics::notes::Level;
use asterion_runtime_values::{arrays, text, values};

use super::queue::{Named, Notice};

/// The value of a field, as `DebugParts` has it.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    /// There is no value.
    Null,
    /// `true` or `false`.
    Boolean(bool),
    /// The digits of a number, so that none is lost.
    Number(String),
    /// A text.
    Text(String),
    /// Several values.
    List(Vec<Part>),
    /// Names with values.
    Object(Vec<Named>),
}

impl Part {
    /// About how many bytes it takes.
    pub(super) fn size(&self) -> usize {
        let inside = match self {
            Part::Null | Part::Boolean(_) => 0,
            Part::Number(text) | Part::Text(text) => text.len(),
            Part::List(items) => items.iter().map(Part::size).sum(),
            Part::Object(fields) => fields
                .iter()
                .map(|field| field.name.len() + field.value.size())
                .sum(),
        };
        inside + size_of::<Part>()
    }
}

impl Display for Part {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Part::Null => formatter.write_str("null"),
            Part::Boolean(value) => value.fmt(formatter),
            Part::Number(text) | Part::Text(text) => formatter.write_str(text),
            Part::List(items) => {
                let items: Vec<String> = items.iter().map(Part::to_string).collect();
                write!(formatter, "[{}]", items.join(", "))
            }
            Part::Object(fields) => {
                let fields = fields.iter();
                let fields: Vec<String> = fields
                    .map(|Named { name, value }| format!("{name}: {value}"))
                    .collect();
                write!(formatter, "{{{}}}", fields.join(", "))
            }
        }
    }
}

impl From<&str> for Part {
    fn from(text: &str) -> Part {
        Part::Text(text.to_owned())
    }
}

impl From<String> for Part {
    fn from(text: String) -> Part {
        Part::Text(text)
    }
}

impl From<Vec<String>> for Part {
    fn from(texts: Vec<String>) -> Part {
        Part::List(texts.into_iter().map(Part::Text).collect())
    }
}

impl From<u32> for Part {
    fn from(number: u32) -> Part {
        Part::Number(number.to_string())
    }
}

impl From<u64> for Part {
    fn from(number: u64) -> Part {
        Part::Number(number.to_string())
    }
}

/// A count of messages, which is never negative.
impl From<i64> for Part {
    fn from(number: i64) -> Part {
        Part::Number(number.max(0).to_string())
    }
}

impl From<usize> for Part {
    fn from(number: usize) -> Part {
        Part::Number(number.to_string())
    }
}

/// The notice in a `Notice` of the program.
pub(super) fn notice(notice: u64) -> Notice {
    let level = match values::tag(objects::field(notice, 0)) {
        0 => Level::Debug,
        1 => Level::Info,
        2 => Level::Warning,
        _ => Level::Error,
    };
    Notice {
        level,
        about: text::string(objects::field(notice, 1)),
        message: text::string(objects::field(notice, 2)),
        fields: named(objects::field(notice, 3)),
    }
}

/// The names and the values of an `Array[(String, DebugParts)]`.
fn named(array: u64) -> Vec<Named> {
    let pairs = elements(array);
    let named = pairs.map(|pair| Named {
        name: text::string(objects::field(pair, 0)),
        value: part(objects::field(pair, 1)),
    });
    named.collect()
}

fn elements(array: u64) -> impl Iterator<Item = u64> {
    (0..arrays::length(array)).map(move |position| arrays::element(array, position))
}

/// The value of a `DebugParts`.
fn part(object: u64) -> Part {
    let inside = || objects::field(object, 0);
    match values::tag(object) {
        1 => Part::Boolean(inside() != 0),
        2 => Part::Number(text::string(inside())),
        3 => Part::Text(text::string(inside())),
        4 => Part::List(elements(inside()).map(part).collect()),
        5 => Part::Object(named(inside())),
        _ => Part::Null,
    }
}

/// An `Option` of a `Notice` of the program.
pub(super) fn some_notice(notice: Option<Notice>) -> u64 {
    notice.map_or_else(text::none, |notice| {
        let level = match notice.level {
            Level::Debug => 0,
            Level::Info => 1,
            Level::Warning => 2,
            Level::Error => 3,
        };
        let made = [
            values::fields(level, &[], 0),
            text::new(&notice.about),
            text::new(&notice.message),
            named_objects(&notice.fields),
        ];
        text::some_object(values::fields(0, &made, 0b1111))
    })
}

fn named_objects(fields: &[Named]) -> u64 {
    let pairs = fields.iter();
    let pairs: Vec<u64> = pairs
        .map(|Named { name, value }| values::fields(0, &[text::new(name), object(value)], 0b11))
        .collect();
    values::object_array(&pairs)
}

fn object(part: &Part) -> u64 {
    match part {
        Part::Null => values::fields(0, &[], 0),
        Part::Boolean(value) => values::fields(1, &[u64::from(*value)], 0),
        Part::Number(digits) => values::fields(2, &[text::new(digits)], 1),
        Part::Text(text) => values::fields(3, &[text::new(text)], 1),
        Part::List(items) => {
            let items: Vec<u64> = items.iter().map(object).collect();
            values::fields(4, &[values::object_array(&items)], 1)
        }
        Part::Object(fields) => values::fields(5, &[named_objects(fields)], 1),
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::values;

    use super::{Level, Named, Notice, Part, notice, some_notice};

    // [PRG-299]
    #[test]
    fn a_notice_is_the_same_after_it_was_an_object() {
        let inside = Named {
            name: "place".to_owned(),
            value: Part::Null,
        };
        let given = Notice::new(Level::Error, "the server", "it is away")
            .with("server", "10.0.0.7:9093")
            .with("seconds", 10_u32)
            .with("messages", 5_000_000_000_i64)
            .with("bytes", u64::MAX)
            .with("partitions", vec!["a/0".to_owned(), "a/1".to_owned()])
            .with("is_new", Part::Boolean(true))
            .with("more", Part::Object(vec![inside]));
        let object = some_notice(Some(given.clone()));
        let found = values::object_in(object);
        assert!(found.is_some());
        let Some(found) = found else {
            return;
        };
        assert_eq!(notice(found), given);
        assert_eq!(
            given.to_string(),
            "it is away server=10.0.0.7:9093 seconds=10 messages=5000000000 bytes=18446744073709551615 \
             partitions=[a/0, a/1] is_new=true more={place: null}"
        );
        objects::release(object);
    }
}
