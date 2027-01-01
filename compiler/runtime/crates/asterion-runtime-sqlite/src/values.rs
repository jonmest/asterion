//! Values that go to `SQLite` and come back. It has only five kinds, so a value of another type is
//! stored as `std/database` says.

use std::fmt::{self, Display, Formatter, Write as _};

use asterion_runtime_database::{DAY, Day, Problem, Value};
use asterion_runtime_values::text::HeldText;
use rusqlite::types::{Assign, ToSql, Value as Stored, ValueRef};

/// Why a value cannot be stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unfit {
    /// It is `NaN`, for which `SQLite` would store null.
    NoNumber,
    /// Its year has more than four digits, or is negative.
    Year,
    /// It is a whole number above the largest one of `SQLite`, which would store it as another one.
    Large,
    /// JSON has no infinite numbers.
    Endless,
    /// JSON has no bytes.
    Bytes,
    /// It was not read.
    Unread,
}

impl Display for Unfit {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Unfit::NoNumber => "is not a number",
            Unfit::Year => "is outside of the years 0 to 9999, which are all that SQLite can store",
            Unfit::Large => {
                "is larger than 9223372036854775807, the largest whole number that SQLite can store"
            }
            Unfit::Endless => "has an element that is not a number in JSON, such as infinity",
            Unfit::Bytes => "is an array of bytes, which JSON cannot have",
            Unfit::Unread => "was not read",
        })
    }
}

/// A value on its way to `SQLite`, which makes a copy of its own of a text and of bytes that are lent.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Given<'value> {
    Lent(ValueRef<'value>),
    Made(Stored),
}

impl ToSql for Given<'_> {
    fn to_sql(&self, place: Assign<'_>) -> rusqlite::Result<()> {
        match self {
            Given::Lent(value) => value.to_sql(place),
            Given::Made(value) => value.to_sql(place),
        }
    }

    fn into_sql(self, place: Assign<'_>) -> rusqlite::Result<()> {
        match self {
            Given::Lent(value) => value.into_sql(place),
            Given::Made(value) => value.into_sql(place),
        }
    }
}

/// A value for a place of a statement, which `what` names if the value cannot stand there.
pub(crate) fn parameter(
    what: impl FnOnce() -> String,
    value: &Value,
) -> Result<Given<'_>, Problem> {
    stored(value).map_err(|unfit| {
        let problem = format!("{} {unfit}", what());
        match unfit {
            Unfit::NoNumber | Unfit::Year | Unfit::Large | Unfit::Endless => {
                Problem::BadInput(problem)
            }
            Unfit::Bytes | Unfit::Unread => Problem::BadValue(problem),
        }
    })
}

fn stored(value: &Value) -> Result<Given<'_>, Unfit> {
    Ok(Given::Made(match value {
        Value::Null => Stored::Null,
        Value::Flag(value) => Stored::Integer(i64::from(*value)),
        Value::Whole(number) | Value::Length(number) => Stored::Integer(*number),
        Value::Float(number) if number.is_nan() => return Err(Unfit::NoNumber),
        Value::Float(number) => Stored::Real(*number),
        Value::Exact(text) | Value::Text(text) | Value::Document(text) => {
            return Ok(Given::Lent(ValueRef::Text(text.as_bytes())));
        }
        Value::Id(digits) => return Ok(Given::Lent(ValueRef::Text(digits.as_bytes()))),
        Value::Moment(micros) => Stored::Text(moment(*micros)?),
        Value::Day(days) => Stored::Text(day(*days)?),
        Value::Hours(micros) => Stored::Text(asterion_runtime_database::hours_text(*micros)),
        Value::Shown { day, micros } => Stored::Text(shown(*day, *micros)?),
        Value::Bytes(bytes) => return Ok(Given::Lent(ValueRef::Blob(bytes))),
        Value::Items(items) => Stored::Text(array(items)?),
        Value::Large(_) => return Err(Unfit::Large),
        Value::Unread => return Err(Unfit::Unread),
    }))
}

/// A day such as `2026-12-21`.
fn day(days: i64) -> Result<String, Unfit> {
    let day = Day::of(days);
    if !(0..=9999).contains(&day.year) {
        return Err(Unfit::Year);
    }
    Ok(format!("{:04}{}", day.year, day.rest))
}

/// A day with the microseconds since midnight as the functions of `SQLite` write them, such as
/// `2026-12-21 09:30:00.250`, so that the order of the text is that of the values.
fn shown(days: i64, micros: i64) -> Result<String, Unfit> {
    let hours = asterion_runtime_database::hours_text(micros);
    Ok(format!("{} {hours}", day(days)?))
}

/// A moment in UTC.
fn moment(micros: i64) -> Result<String, Unfit> {
    shown(micros.div_euclid(DAY), micros.rem_euclid(DAY))
}

/// The items as an array of JSON, which `json_each` of `SQLite` reads.
fn array(items: &[Value]) -> Result<String, Unfit> {
    let mut written = Vec::with_capacity(items.len());
    for item in items {
        written.push(match item {
            Value::Null => "null".to_owned(),
            Value::Flag(value) => value.to_string(),
            Value::Whole(number) | Value::Length(number) => number.to_string(),
            Value::Float(number) if !number.is_finite() => {
                return Err(Unfit::Endless);
            }
            Value::Float(number) => format!("{number:e}"),
            Value::Exact(text) | Value::Text(text) => quoted(text),
            Value::Id(digits) => quoted(digits),
            Value::Moment(micros) => quoted(&moment(*micros)?),
            Value::Day(days) => quoted(&day(*days)?),
            Value::Hours(micros) => quoted(&asterion_runtime_database::hours_text(*micros)),
            Value::Shown { day, micros } => quoted(&shown(*day, *micros)?),
            Value::Document(json) => json.to_string(),
            Value::Items(items) => array(items)?,
            Value::Bytes(_) => return Err(Unfit::Bytes),
            Value::Large(_) => return Err(Unfit::Large),
            Value::Unread => return Err(Unfit::Unread),
        });
    }
    Ok(format!("[{}]", written.join(",")))
}

/// Text in the quotes of JSON.
fn quoted(text: &str) -> String {
    let mut written = String::with_capacity(text.len() + 2);
    written.push('"');
    for character in text.chars() {
        match character {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            // Writing to a `String` cannot fail.
            '\0'..='\u{1f}' => write!(written, "\\u{:04x}", u32::from(character)).unwrap_or(()),
            other => written.push(other),
        }
    }
    written.push('"');
    written
}

/// A value that `SQLite` gave.
pub(crate) fn read(value: ValueRef<'_>) -> Value {
    match value {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(number) => Value::Whole(number),
        ValueRef::Real(number) => Value::Float(number),
        ValueRef::Text(text) => HeldText::from_bytes(text).map_or(Value::Unread, Value::Text),
        ValueRef::Blob(bytes) => Value::Bytes(bytes.to_vec()),
    }
}

/// The kind of an answer column, as its values are read, so that no second scan is needed.
pub(crate) struct Kinds {
    states: Vec<Option<&'static str>>,
}

impl Kinds {
    /// Kinds for `width` columns, none known before a value comes.
    pub(crate) fn new(width: usize) -> Kinds {
        Kinds {
            states: vec![None; width],
        }
    }

    /// Notes a value of the column at `position`.
    pub(crate) fn note(&mut self, position: usize, value: &Value) {
        let Some(kind) = kind_of(value) else {
            return;
        };
        let Some(state) = self.states.get_mut(position) else {
            return;
        };
        *state = match *state {
            None => Some(kind),
            Some(other) if other == kind => Some(other),
            Some(_) => Some("ANY"),
        };
    }

    /// The kind of the column at `position`.
    pub(crate) fn kind(&self, position: usize) -> &'static str {
        self.states
            .get(position)
            .copied()
            .flatten()
            .unwrap_or("ANY")
    }
}

/// The kind of one value, or `None` for one that does not say.
fn kind_of(value: &Value) -> Option<&'static str> {
    match value {
        Value::Whole(_) => Some("INTEGER"),
        Value::Float(_) => Some("REAL"),
        Value::Text(_) | Value::Unread => Some("TEXT"),
        Value::Bytes(_) => Some("BLOB"),
        Value::Null
        | Value::Flag(_)
        | Value::Exact(_)
        | Value::Moment(_)
        | Value::Day(_)
        | Value::Hours(_)
        | Value::Shown { .. }
        | Value::Id(_)
        | Value::Document(_)
        | Value::Items(_)
        | Value::Length(_)
        | Value::Large(_) => None,
    }
}

/// The type of a column of an answer: that of its values, because `SQLite` says none for what a
/// statement calculates.
#[cfg(test)]
pub(crate) fn kind(rows: &[Vec<Value>], position: usize) -> &'static str {
    let mut kinds = Kinds::new(position.saturating_add(1));
    for row in rows {
        if let Some(value) = row.get(position) {
            kinds.note(position, value);
        }
    }
    kinds.kind(position)
}

#[cfg(test)]
mod tests {
    use asterion_runtime_database::Value;
    use rusqlite::types::{Value as Stored, ValueRef};

    use super::{Given, Kinds, kind, parameter};

    fn text(value: &Value) -> Option<String> {
        match parameter(String::new, value).ok()? {
            Given::Made(Stored::Text(text)) => Some(text),
            Given::Made(_) | Given::Lent(_) => None,
        }
    }

    // [PRG-70]
    #[test]
    fn times_and_arrays_are_text_that_sqlite_understands() {
        let time = text(&Value::Moment(1_798_104_600_250_000));
        assert_eq!(time.as_deref(), Some("2026-12-24 09:30:00.250"));
        assert_eq!(text(&Value::Moment(i64::MAX)), None);
        assert_eq!(text(&Value::Day(20_809)).as_deref(), Some("2026-12-22"));
        assert_eq!(text(&Value::Day(i64::from(i32::MAX))), None);
        let hours = text(&Value::Hours(34_200_250_000));
        assert_eq!(hours.as_deref(), Some("09:30:00.250"));
        let days = vec![Value::Shown {
            day: -1,
            micros: 1000,
        }];
        let days = text(&Value::Items(days));
        assert_eq!(days.as_deref(), Some(r#"["1969-12-31 00:00:00.001"]"#));
        let items = vec![
            Value::Null,
            Value::Whole(7),
            Value::Float(0.5),
            Value::Text("a\"\\\n".into()),
        ];
        let written = text(&Value::Items(items));
        assert_eq!(written.as_deref(), Some(r#"[null,7,5e-1,"a\"\\\u000a"]"#));
        assert_eq!(text(&Value::Items(vec![Value::Bytes(vec![1])])), None);
        assert!(parameter(String::new, &Value::Float(f64::NAN)).is_err());
    }

    // [PRG-70]
    #[test]
    fn texts_and_bytes_are_lent() {
        let (text, bytes) = (Value::Text("a".into()), Value::Bytes(vec![1, 2]));
        let lent = |value| parameter(String::new, value).ok();
        assert_eq!(lent(&text), Some(Given::Lent(ValueRef::Text(b"a"))));
        assert_eq!(lent(&bytes), Some(Given::Lent(ValueRef::Blob(&[1, 2]))));
    }

    // [PRG-70]
    #[test]
    fn the_type_of_a_column_is_that_of_its_values() {
        let rows = vec![
            vec![Value::Null, Value::Whole(1), Value::Null],
            vec![Value::Text("a".into()), Value::Float(1.0), Value::Null],
        ];
        assert_eq!(kind(&rows, 0), "TEXT");
        assert_eq!(kind(&rows, 1), "ANY");
        assert_eq!(kind(&rows, 2), "ANY");
    }

    // [PRG-70]
    #[test]
    fn kinds_are_learned_as_the_values_come() {
        let mut kinds = Kinds::new(4);
        let first = [
            Value::Null,
            Value::Whole(1),
            Value::Bytes(vec![1]),
            Value::Text("a".into()),
        ];
        for (position, value) in first.iter().enumerate() {
            kinds.note(position, value);
        }
        kinds.note(0, &Value::Null);
        assert_eq!(kinds.kind(0), "ANY");
        kinds.note(0, &Value::Whole(2));
        kinds.note(1, &Value::Whole(2));
        kinds.note(2, &Value::Unread);
        assert_eq!(kinds.kind(0), "INTEGER");
        assert_eq!(kinds.kind(1), "INTEGER");
        assert_eq!(kinds.kind(2), "ANY");
        assert_eq!(kinds.kind(3), "TEXT");
    }
}
