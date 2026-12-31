//! `ColumnValue` of `std/database/driver`, as a Rust value and as an object of the program, and the
//! answers and the rows that hold such values.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::text::{self, HeldText};
use asterion_runtime_values::{arrays, bytes, values};

/// The most memory that the answer to one statement can take.
pub const MOST_BYTES: usize = 256 * 1024 * 1024;

/// A value of a database: the variants of `ColumnValue`.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// No value.
    Null,
    /// `true` or `false`.
    Flag(bool),
    /// A whole number.
    Whole(i64),
    /// A floating-point number.
    Float(f64),
    /// The digits of an exact number.
    Exact(HeldText),
    /// Text.
    Text(HeldText),
    /// The microseconds since 1970 of a `Time`.
    Moment(i64),
    /// The text of a UUID.
    Id(String),
    /// The text of JSON.
    Document(HeldText),
    /// Bytes.
    Bytes(Vec<u8>),
    /// An array.
    Items(Vec<Value>),
    /// A value of a type that is not read.
    Unread,
    /// The days since the start of 1970 of a `date`.
    Day(i64),
    /// The microseconds since midnight of a `time`.
    Hours(i64),
    /// The day and the microseconds since midnight of a `timestamp`.
    Shown {
        /// The days since the start of 1970.
        day: i64,
        /// The microseconds since midnight.
        micros: i64,
    },
    /// The microseconds of a `Duration`.
    Length(i64),
    /// A whole number above the largest `i64`.
    Large(u64),
}

/// The name of a column and the name of its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The name of the column, which each part of an answer has.
    pub name: Arc<str>,
    /// The name of its type in the database.
    pub kind: Cow<'static, str>,
}

/// The answer to a statement.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Answer {
    /// The columns, in order.
    pub columns: Vec<Column>,
    /// The rows, each with a value for each column.
    pub rows: Vec<Vec<Value>>,
    /// How many rows the statement found or changed.
    pub count: u64,
    /// How long the statement waited for a connection.
    pub waited: Duration,
}

/// Rows that are added to a table all at once.
#[derive(Debug, Clone, PartialEq)]
pub struct Added {
    /// The name of the table. A dot stands between a schema and a table.
    pub table: String,
    /// The names of the columns.
    pub columns: Vec<String>,
    /// The rows, each with a value for each column.
    pub rows: Vec<Vec<Value>>,
}

/// The variant of an object.
#[must_use]
pub fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// The elements of an array of objects.
#[must_use]
pub fn elements(array: u64) -> Vec<u64> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| arrays::element(array, position))
        .collect()
}

impl Value {
    /// The value in an object of the program.
    #[must_use]
    pub fn from_object(object: u64) -> Value {
        let tag = tag(object);
        if tag == 0 {
            return Value::Null;
        }
        if tag == 15 {
            return Value::Unread;
        }
        let field = objects::field(object, 0);
        match tag {
            1 => Value::Flag(field != 0),
            2 => Value::Whole(field.cast_signed()),
            3 => Value::Float(f64::from_bits(field)),
            4 => Value::Exact(text::as_str(field).into()),
            5 => Value::Text(text::as_str(field).into()),
            6 => Value::Bytes(bytes::to_vec(field)),
            8 => Value::Moment(field.cast_signed()),
            9 => Value::Day(field.cast_signed()),
            10 => Value::Hours(field.cast_signed()),
            11 => Value::Shown {
                day: objects::field(field, 0).cast_signed(),
                micros: objects::field(field, 1).cast_signed(),
            },
            12 => Value::Id(id_text(field)),
            13 => Value::Document(text::as_str(field).into()),
            14 => Value::Length(field.cast_signed()),
            16 => Value::Large(field),
            _ => Value::Items(
                elements(field)
                    .into_iter()
                    .map(Value::from_object)
                    .collect(),
            ),
        }
    }

    /// The value as an object of the program, which takes over its texts.
    #[must_use]
    pub fn object(self) -> u64 {
        match self {
            Value::Null => values::fields(0, &[], 0),
            Value::Flag(value) => values::fields(1, &[u64::from(value)], 0),
            Value::Whole(value) => values::fields(2, &[value.cast_unsigned()], 0),
            Value::Float(value) => values::fields(3, &[value.to_bits()], 0),
            Value::Exact(digits) => values::fields(4, &[digits.given()], 1),
            Value::Text(value) => values::fields(5, &[value.given()], 1),
            Value::Bytes(value) => values::fields(6, &[bytes::array(&value)], 1),
            Value::Items(items) => {
                let made: Vec<u64> = items.into_iter().map(Value::object).collect();
                values::fields(7, &[values::object_array(&made)], 1)
            }
            Value::Moment(micros) => values::fields(8, &[micros.cast_unsigned()], 0),
            Value::Day(day) => values::fields(9, &[day.cast_unsigned()], 0),
            Value::Hours(micros) => values::fields(10, &[micros.cast_unsigned()], 0),
            Value::Shown { day, micros } => {
                let fields = [day.cast_unsigned(), micros.cast_unsigned()];
                values::fields(11, &[values::fields(0, &fields, 0)], 1)
            }
            Value::Id(value) => values::fields(12, &[id_object(&value)], 1),
            Value::Document(value) => values::fields(13, &[value.given()], 1),
            Value::Length(micros) => values::fields(14, &[micros.cast_unsigned()], 0),
            Value::Unread => values::fields(15, &[], 0),
            Value::Large(number) => values::fields(16, &[number], 0),
        }
    }

    /// About how many bytes of memory the value takes.
    #[must_use]
    pub fn size(&self) -> usize {
        const EACH: usize = 32;
        EACH + match self {
            Value::Exact(text) | Value::Text(text) | Value::Document(text) => text.len(),
            Value::Id(digits) => digits.len(),
            Value::Bytes(bytes) => bytes.len(),
            Value::Items(items) => items.iter().map(Value::size).sum(),
            Value::Null
            | Value::Flag(_)
            | Value::Whole(_)
            | Value::Large(_)
            | Value::Float(_)
            | Value::Moment(_)
            | Value::Unread
            | Value::Day(_)
            | Value::Hours(_)
            | Value::Shown { .. }
            | Value::Length(_) => 0,
        }
    }
}

impl Answer {
    /// The `Rows` of the program, which take over the texts of the values.
    #[must_use]
    pub fn object(self) -> u64 {
        let columns: Vec<u64> = self
            .columns
            .iter()
            .map(|column| {
                let made = [text::new(&column.name), text::new(&column.kind)];
                values::fields(0, &made, 0b11)
            })
            .collect();
        let rows: Vec<u64> = self
            .rows
            .into_iter()
            .map(|row| {
                let made: Vec<u64> = row.into_iter().map(Value::object).collect();
                values::object_array(&made)
            })
            .collect();
        let made = [
            values::object_array(&columns),
            values::object_array(&rows),
            self.count,
            u64::try_from(self.waited.as_micros()).unwrap_or(u64::MAX),
        ];
        values::fields(0, &made, 0b011)
    }
}

/// The digits of a `Uuid`, which is an object with its two halves, with `-` between the groups.
fn id_text(id: u64) -> String {
    let (high, low) = (objects::field(id, 0), objects::field(id, 1));
    let end = low & 0xffff_ffff_ffff;
    let (first, second, third) = (high >> 32, (high >> 16) & 0xffff, high & 0xffff);
    format!(
        "{first:08x}-{second:04x}-{third:04x}-{:04x}-{end:012x}",
        low >> 48
    )
}

/// The `Uuid` with these digits. A database gives no others.
fn id_object(digits: &str) -> u64 {
    let number = u128::from_str_radix(&digits.replace('-', ""), 16).unwrap_or_default();
    let half = |number: u128| u64::try_from(number & u128::from(u64::MAX)).unwrap_or_default();
    values::fields(0, &[half(number >> 64), half(number)], 0)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::Value;

    // [PRG-28]
    #[test]
    fn values_become_objects_and_come_back() {
        let all = vec![
            Value::Null,
            Value::Flag(true),
            Value::Whole(-7),
            Value::Float(0.5),
            Value::Exact("12.50".into()),
            Value::Text("a".into()),
            Value::Moment(-1001),
            Value::Id("0192f3c1-7c4e-7b0a-9d53-0c6a2b1e4f88".into()),
            Value::Length(-5),
            Value::Document("{}".into()),
            Value::Bytes(vec![0, 255]),
            Value::Unread,
            Value::Day(-1),
            Value::Hours(1001),
            Value::Shown {
                day: -2,
                micros: 3003,
            },
        ];
        let value = Value::Items(all);
        let object = value.clone().object();
        assert_eq!(Value::from_object(object), value);
        objects::release(object);
    }
}
