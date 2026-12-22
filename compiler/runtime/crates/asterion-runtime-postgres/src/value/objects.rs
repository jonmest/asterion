//! `Value` of `std/postgres`, as a Rust value and as an object of the program, and the answers
//! that hold them.

use asterion_abi::{SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_values::{arrays, bytes, text, values};

/// A value of Postgres: the variants of `Value`, in the order of its declaration.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    Null,
    Flag(bool),
    Whole(i64),
    Float(f64),
    /// The digits of a `numeric`.
    Exact(String),
    Text(String),
    /// The milliseconds since 1970 of a `timestamptz`.
    Moment(i64),
    /// The text of a `uuid`.
    Id(String),
    /// The text of a `json` or `jsonb`.
    Document(String),
    Bytes(Vec<u8>),
    Items(Vec<Value>),
    /// A value of a type that is not read.
    Unread,
    /// The days since the start of 1970 of a `date`.
    Day(i64),
    /// The milliseconds since midnight of a `time`.
    Hours(i64),
    /// The day and the milliseconds since midnight of a `timestamp`.
    Shown {
        day: i64,
        millis: i64,
    },
}

/// The name of a column and the name of its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Column {
    pub(crate) name: String,
    pub(crate) kind: String,
}

/// The answer to a statement.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Answer {
    pub(crate) columns: Vec<Column>,
    pub(crate) rows: Vec<Vec<Value>>,
    /// How many rows the statement found or changed.
    pub(crate) count: u64,
}

/// The variant of an object.
pub(crate) fn tag(object: u64) -> u16 {
    Shape::from_word(memory::read(object, SHAPE)).map_or(0, |shape| shape.tag)
}

/// The elements of an array of objects.
pub(crate) fn elements(array: u64) -> Vec<u64> {
    let length = arrays::length(array);
    (0..length)
        .map(|position| arrays::element(array, position))
        .collect()
}

impl Value {
    /// The value in an object of the program.
    pub(crate) fn from_object(object: u64) -> Value {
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
            6 => Value::Moment(field.cast_signed()),
            7 => Value::Id(text::string(field)),
            8 => Value::Document(text::string(field)),
            9 => Value::Bytes(bytes::to_vec(field)),
            12 => Value::Day(field.cast_signed()),
            13 => Value::Hours(field.cast_signed()),
            14 => Value::Shown {
                day: field.cast_signed(),
                millis: objects::field(object, 1).cast_signed(),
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
    pub(crate) fn object(&self) -> u64 {
        match self {
            Value::Null => values::fields(0, &[], 0),
            Value::Flag(value) => values::fields(1, &[u64::from(*value)], 0),
            Value::Whole(value) => values::fields(2, &[value.cast_unsigned()], 0),
            Value::Float(value) => values::fields(3, &[value.to_bits()], 0),
            Value::Exact(digits) => values::fields(4, &[text::new(digits)], 1),
            Value::Text(value) => values::fields(5, &[text::new(value)], 1),
            Value::Moment(millis) => values::fields(6, &[millis.cast_unsigned()], 0),
            Value::Id(value) => values::fields(7, &[text::new(value)], 1),
            Value::Document(value) => values::fields(8, &[text::new(value)], 1),
            Value::Bytes(value) => values::fields(9, &[bytes::array(value)], 1),
            Value::Items(items) => {
                let made: Vec<u64> = items.iter().map(Value::object).collect();
                values::fields(10, &[values::object_array(&made)], 1)
            }
            Value::Unread => values::fields(11, &[], 0),
            Value::Day(day) => values::fields(12, &[day.cast_unsigned()], 0),
            Value::Hours(millis) => values::fields(13, &[millis.cast_unsigned()], 0),
            Value::Shown { day, millis } => {
                let fields = [day.cast_unsigned(), millis.cast_unsigned()];
                values::fields(14, &fields, 0)
            }
        }
    }
}

impl Answer {
    /// A new object with the `Rows` of the program.
    pub(crate) fn object(&self) -> u64 {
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
            Value::Moment(-1),
            Value::Id("b".into()),
            Value::Document("{}".into()),
            Value::Bytes(vec![0, 255]),
            Value::Unread,
            Value::Day(-1),
            Value::Hours(1),
            Value::Shown { day: -2, millis: 3 },
        ];
        let value = Value::Items(all);
        let object = value.object();
        assert_eq!(Value::from_object(object), value);
        objects::release(object);
    }
}
