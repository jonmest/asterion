//! Values that go to the server as parameters. The server says which type it needs in each place,
//! and only a value that fits goes there. Values are sent in the text form of Postgres, which it
//! has for every type, and bytes as they are.

use std::error::Error;
use std::fmt::Write as _;

use tokio_postgres::types::private::BytesMut;
use tokio_postgres::types::{Format, IsNull, Kind, ToSql, Type, to_sql_checked};

use super::{Value, decode, times};
use crate::problems::Problem;

/// A parameter as it is sent.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Parameter {
    Null,
    Text(String),
    Bytes(Vec<u8>),
}

impl ToSql for Parameter {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        match self {
            Parameter::Null => return Ok(IsNull::Yes),
            Parameter::Text(text) => out.extend_from_slice(text.as_bytes()),
            Parameter::Bytes(bytes) => out.extend_from_slice(bytes),
        }
        Ok(IsNull::No)
    }

    fn accepts(_: &Type) -> bool {
        true
    }

    fn encode_format(&self, _: &Type) -> Format {
        match self {
            Parameter::Null | Parameter::Text(_) => Format::Text,
            Parameter::Bytes(_) => Format::Binary,
        }
    }

    to_sql_checked!();
}

/// The parameters of a statement that needs values of these types.
pub(crate) fn parameters(values: &[Value], types: &[Type]) -> Result<Vec<Parameter>, Problem> {
    if values.len() != types.len() {
        return Err(Problem::BadValue(format!(
            "the statement has {} places for values, and {} were given; a `${{}}` cannot stand \
             inside of quotes",
            types.len(),
            values.len()
        )));
    }
    let mut made = Vec::with_capacity(values.len());
    for (position, (value, ty)) in values.iter().zip(types).enumerate() {
        let Some(parameter) = parameter(value, ty) else {
            return Err(Problem::BadValue(format!(
                "the value ${} is {}, which does not fit `{}`",
                position + 1,
                described(value),
                decode::kind(ty)
            )));
        };
        made.push(parameter);
    }
    Ok(made)
}

/// A value for people.
fn described(value: &Value) -> String {
    match value {
        Value::Null => "null".to_owned(),
        Value::Flag(_) => "a `Bool`".to_owned(),
        Value::Whole(number) => format!("the whole number {number}"),
        Value::Float(_) => "a floating-point number".to_owned(),
        Value::Exact(_) => "a `Decimal`".to_owned(),
        Value::Text(_) => "a `String`".to_owned(),
        Value::Moment(_) => "a `Time`".to_owned(),
        Value::Id(_) => "a `Uuid`".to_owned(),
        Value::Document(_) => "`Json`".to_owned(),
        Value::Bytes(_) => "bytes".to_owned(),
        Value::Items(_) => "an array with other elements".to_owned(),
        Value::Unread => "a value that was not read".to_owned(),
        Value::Day(_) => "a `Date`".to_owned(),
        Value::Hours(_) => "a `TimeOfDay`".to_owned(),
        Value::Shown { .. } => "a `DateTime`".to_owned(),
    }
}

/// A value for a place of this type, or `None` if it does not fit.
fn parameter(value: &Value, ty: &Type) -> Option<Parameter> {
    if *value == Value::Null {
        return Some(Parameter::Null);
    }
    if let Value::Bytes(bytes) = value
        && inside(ty).name() == "bytea"
    {
        return Some(Parameter::Bytes(bytes.clone()));
    }
    text(value, ty).map(Parameter::Text)
}

/// The type that a domain limits, or the type itself.
fn inside(ty: &Type) -> &Type {
    if let Kind::Domain(ty) = ty.kind() {
        inside(ty)
    } else {
        ty
    }
}

/// The text form of a value of this type, or `None` if it does not fit.
fn text(value: &Value, ty: &Type) -> Option<String> {
    let ty = inside(ty);
    if let Kind::Array(element) = ty.kind() {
        let Value::Items(items) = value else {
            return None;
        };
        return array(items, element);
    }
    match value {
        Value::Flag(value) => (ty.name() == "bool").then(|| value.to_string()),
        Value::Whole(number) => fits(*number, ty.name()).then(|| number.to_string()),
        Value::Float(number) => matches!(ty.name(), "float4" | "float8").then(|| float(*number)),
        Value::Exact(digits) => (ty.name() == "numeric").then(|| digits.clone()),
        Value::Text(text) => takes_text(ty.name()).then(|| text.clone()),
        Value::Moment(millis) => (ty.name() == "timestamptz").then(|| times::text(*millis)),
        Value::Day(day) => (ty.name() == "date").then(|| times::day_text(*day)),
        Value::Hours(millis) => (ty.name() == "time").then(|| times::hours_text(*millis)),
        Value::Shown { day, millis } => {
            (ty.name() == "timestamp").then(|| times::shown_text(*day, *millis))
        }
        Value::Id(id) => (ty.name() == "uuid").then(|| id.clone()),
        Value::Document(json) => matches!(ty.name(), "json" | "jsonb").then(|| json.clone()),
        Value::Bytes(bytes) => (ty.name() == "bytea").then(|| hex(bytes)),
        Value::Null | Value::Items(_) | Value::Unread => None,
    }
}

/// Whether a whole number is one of a type.
fn fits(number: i64, name: &str) -> bool {
    match name {
        "int2" => i16::try_from(number).is_ok(),
        "int4" => i32::try_from(number).is_ok(),
        "oid" => u32::try_from(number).is_ok(),
        "int8" | "numeric" => true,
        _ => false,
    }
}

/// Whether text can stand for a value of a type: for text, for dates and times without a zone, and
/// for types that Asterion has no type for, such as `interval`, `inet`, and the enums of the
/// database.
fn takes_text(name: &str) -> bool {
    !matches!(
        name,
        "bool"
            | "int2"
            | "int4"
            | "int8"
            | "oid"
            | "float4"
            | "float8"
            | "numeric"
            | "timestamptz"
            | "uuid"
            | "json"
            | "jsonb"
            | "bytea"
    )
}

/// The shortest text that gives the same number.
fn float(number: f64) -> String {
    if number.is_nan() {
        "NaN".to_owned()
    } else if number.is_infinite() {
        let sign = if number > 0.0 { "" } else { "-" };
        format!("{sign}Infinity")
    } else {
        format!("{number:e}")
    }
}

/// `\x` and two digits for each byte.
fn hex(bytes: &[u8]) -> String {
    let mut written = "\\x".to_owned();
    for byte in bytes {
        // Writing to a `String` cannot fail.
        write!(written, "{byte:02x}").ok();
    }
    written
}

/// `{"a",NULL,"b"}`, with `\` before each `"` and `\` of an element.
fn array(items: &[Value], element: &Type) -> Option<String> {
    let mut written = Vec::with_capacity(items.len());
    for item in items {
        written.push(if *item == Value::Null {
            "NULL".to_owned()
        } else if let Value::Items(items) = item {
            array(items, element)?
        } else {
            let text = text(item, element)?;
            format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
        });
    }
    Some(format!("{{{}}}", written.join(",")))
}

#[cfg(test)]
mod tests {
    use tokio_postgres::types::Type;

    use super::{Parameter, parameters};
    use crate::problems::Problem;
    use crate::value::Value;

    fn sent(value: Value, ty: Type) -> Option<String> {
        match parameters(&[value], &[ty]).ok()?.pop()? {
            Parameter::Text(text) => Some(text),
            Parameter::Null | Parameter::Bytes(_) => None,
        }
    }

    // [PRG-28]
    #[test]
    fn a_value_is_sent_only_where_its_type_fits() {
        assert_eq!(sent(Value::Whole(7), Type::INT2).as_deref(), Some("7"));
        assert_eq!(sent(Value::Whole(70_000), Type::INT2), None);
        assert_eq!(sent(Value::Whole(7), Type::TEXT), None);
        assert_eq!(sent(Value::Whole(7), Type::NUMERIC).as_deref(), Some("7"));
        assert_eq!(sent(Value::Text("7".into()), Type::INT4), None);
        let day = Value::Text("2026-12-21".into());
        assert_eq!(sent(day, Type::DATE).as_deref(), Some("2026-12-21"));
        assert_eq!(
            sent(Value::Float(0.1), Type::FLOAT8).as_deref(),
            Some("1e-1")
        );
        let infinite = sent(Value::Float(f64::NEG_INFINITY), Type::FLOAT4);
        assert_eq!(infinite.as_deref(), Some("-Infinity"));
        assert_eq!(sent(Value::Float(0.1), Type::NUMERIC), None);
        assert_eq!(sent(Value::Unread, Type::TEXT), None);
    }

    // [PRG-28]
    #[test]
    fn an_array_keeps_quotes_commas_and_nulls_apart() {
        let items = vec![
            Value::Text("a,b".into()),
            Value::Null,
            Value::Text("NULL".into()),
            Value::Text("say \"\\\"}".into()),
        ];
        let written = sent(Value::Items(items), Type::TEXT_ARRAY);
        assert_eq!(
            written.as_deref(),
            Some(r#"{"a,b",NULL,"NULL","say \"\\\"}"}"#)
        );
        let bytes = Value::Items(vec![Value::Bytes(vec![0, 171])]);
        let written = sent(bytes, Type::BYTEA_ARRAY);
        assert_eq!(written.as_deref(), Some(r#"{"\\x00ab"}"#));
        let mixed = Value::Items(vec![Value::Whole(1)]);
        assert_eq!(sent(mixed, Type::TEXT_ARRAY), None);
    }

    // [PRG-28]
    #[test]
    fn the_message_names_the_value_and_the_type() {
        let values = [Value::Whole(1), Value::Text("a".into())];
        let found = parameters(&values, &[Type::INT4, Type::INT4]);
        let message = "the value $2 is a `String`, which does not fit `int4`";
        assert_eq!(found, Err(Problem::BadValue(message.into())));
        let found = parameters(&values, &[]);
        assert!(matches!(found, Err(Problem::BadValue(text)) if text.contains("quotes")));
    }
}
