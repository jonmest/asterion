//! `Value` of `std/database`, as a Rust value and as an object of the program, the statements that
//! have them, and the answers that hold them.

use std::time::Duration;

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::{arrays, bytes, text, values};

/// A value of a database: the variants of `Value`, in the order of its declaration.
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
    Exact(String),
    /// Text.
    Text(String),
    /// The microseconds since 1970 of a moment.
    Moment(i64),
    /// The text of a UUID.
    Id(String),
    /// The text of JSON.
    Document(String),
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
}

/// The name of a column and the name of its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The name of the column.
    pub name: String,
    /// The name of its type in the database.
    pub kind: String,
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

/// A change of the tables, with a name that no other one in its list has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Migration {
    /// The name.
    pub name: String,
    /// The statements, as they stand in a file.
    pub sql: String,
}

/// A statement and its values, which go to the database apart from its text.
#[derive(Debug, Clone, PartialEq)]
pub struct Statement {
    /// The text between the values, with one piece more than there are values.
    pieces: Vec<String>,
    /// The values, in order.
    pub values: Vec<Value>,
}

impl Statement {
    /// A statement of its text and its values, which stand for `$1` and so on in it.
    #[must_use]
    pub fn new(pieces: &[&str], values: Vec<Value>) -> Statement {
        Statement {
            pieces: pieces.iter().map(|&piece| piece.to_owned()).collect(),
            values,
        }
    }

    /// The statement in a `Query` of the program.
    #[must_use]
    pub fn from_object(query: u64) -> Statement {
        let pieces = elements(objects::field(query, 0));
        let values = elements(objects::field(query, 1));
        Statement {
            pieces: pieces.into_iter().map(text::string).collect(),
            values: values.into_iter().map(Value::from_object).collect(),
        }
    }

    /// Its text, with `mark` and 1 for its first value, as in `$1`.
    #[must_use]
    pub fn text(&self, mark: char) -> String {
        let mut text = String::new();
        for (position, piece) in self.pieces.iter().enumerate() {
            if position > 0 {
                text.push(mark);
                text.push_str(&position.to_string());
            }
            text.push_str(piece);
        }
        text
    }
}

/// The variant of an object.
#[must_use]
pub fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// A new record of the program with a number and the `Held` that keeps it in use.
pub(crate) fn numbered(number: u64, held: u64) -> u64 {
    values::fields(0, &[number, held], 0b10)
}

/// The elements of an array of objects.
#[must_use]
pub fn elements(array: u64) -> Vec<u64> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| arrays::element(array, position))
        .collect()
}

/// The microseconds of a field with milliseconds: `Time` and `TimeOfDay` of the program count those.
/// These two functions are all that knows it.
fn from_millis(field: u64) -> i64 {
    field.cast_signed().saturating_mul(1000)
}

/// The field with milliseconds for this many microseconds, rounded down.
fn to_millis(micros: i64) -> u64 {
    micros.div_euclid(1000).cast_unsigned()
}

impl Value {
    /// The value in an object of the program.
    #[must_use]
    pub fn from_object(object: u64) -> Value {
        let tag = tag(object);
        if tag == 0 || tag == 11 {
            return if tag == 0 { Value::Null } else { Value::Unread };
        }
        let field = objects::field(object, 0);
        match tag {
            1 => Value::Flag(field != 0),
            2 => Value::Whole(field.cast_signed()),
            3 => Value::Float(f64::from_bits(field)),
            4 => Value::Exact(text::string(field)),
            5 => Value::Text(text::string(field)),
            6 => Value::Moment(from_millis(field)),
            7 => Value::Id(id_text(field)),
            8 => Value::Document(text::string(field)),
            9 => Value::Bytes(bytes::to_vec(field)),
            12 => Value::Day(field.cast_signed()),
            13 => Value::Hours(from_millis(field)),
            14 => Value::Shown {
                day: field.cast_signed(),
                micros: from_millis(objects::field(object, 1)),
            },
            _ => Value::Items(
                elements(field)
                    .into_iter()
                    .map(Value::from_object)
                    .collect(),
            ),
        }
    }

    /// A new object of the program with the value.
    #[must_use]
    pub fn object(&self) -> u64 {
        match self {
            Value::Null => values::fields(0, &[], 0),
            Value::Flag(value) => values::fields(1, &[u64::from(*value)], 0),
            Value::Whole(value) => values::fields(2, &[value.cast_unsigned()], 0),
            Value::Float(value) => values::fields(3, &[value.to_bits()], 0),
            Value::Exact(digits) => values::fields(4, &[text::new(digits)], 1),
            Value::Text(value) => values::fields(5, &[text::new(value)], 1),
            Value::Moment(micros) => values::fields(6, &[to_millis(*micros)], 0),
            Value::Id(value) => values::fields(7, &[id_object(value)], 1),
            Value::Document(value) => values::fields(8, &[text::new(value)], 1),
            Value::Bytes(value) => values::fields(9, &[bytes::array(value)], 1),
            Value::Items(items) => {
                let made: Vec<u64> = items.iter().map(Value::object).collect();
                values::fields(10, &[values::object_array(&made)], 1)
            }
            Value::Unread => values::fields(11, &[], 0),
            Value::Day(day) => values::fields(12, &[day.cast_unsigned()], 0),
            Value::Hours(micros) => values::fields(13, &[to_millis(*micros)], 0),
            Value::Shown { day, micros } => {
                let fields = [day.cast_unsigned(), to_millis(*micros)];
                values::fields(14, &fields, 0)
            }
        }
    }
}

impl Answer {
    /// A new object with the `Rows` of the program.
    #[must_use]
    pub fn object(&self) -> u64 {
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
            .iter()
            .map(|row| {
                let made: Vec<u64> = row.iter().map(Value::object).collect();
                values::object_array(&made)
            })
            .collect();
        let made = [
            values::object_array(&columns),
            values::object_array(&rows),
            self.count,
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
            Value::Moment(-1000),
            Value::Id("0192f3c1-7c4e-7b0a-9d53-0c6a2b1e4f88".into()),
            Value::Document("{}".into()),
            Value::Bytes(vec![0, 255]),
            Value::Unread,
            Value::Day(-1),
            Value::Hours(1000),
            Value::Shown {
                day: -2,
                micros: 3000,
            },
        ];
        let value = Value::Items(all);
        let object = value.object();
        assert_eq!(Value::from_object(object), value);
        objects::release(object);
    }
}
