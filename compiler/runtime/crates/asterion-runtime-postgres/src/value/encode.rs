//! Values that go to the server. The server says which type it needs in each place, and only a
//! value that fits goes there. Values are sent in the text form of Postgres, which it has for every
//! type, and bytes as they are. No failure says what a value is, only of which type it is.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::sync::Arc;

use asterion_runtime_database::{Problem, Value};

use super::types::{Form, Type};
use super::{arrays, times};
use crate::wire::Given;

/// Why a value cannot stand in its place, as it goes on after the name of the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unfit {
    /// It has another type.
    Type(String),
    /// Its type is right, but the server cannot keep this one.
    Input(String),
}

impl Unfit {
    /// The problem of a value with this name.
    pub(crate) fn of(self, value: &str) -> Problem {
        match self {
            Unfit::Type(problem) => Problem::BadValue(format!("{value} {problem}")),
            Unfit::Input(problem) => Problem::BadInput(format!("{value} {problem}")),
        }
    }
}

/// The values for a statement that needs these types.
pub(crate) fn given<'value>(
    values: &'value [Value],
    types: &[Arc<Type>],
) -> Result<Vec<Given<'value>>, Problem> {
    if values.len() != types.len() {
        return Err(Problem::places(types.len(), values.len()));
    }
    let mut made = Vec::with_capacity(values.len());
    for (position, (value, ty)) in values.iter().zip(types).enumerate() {
        let one = match (value, &ty.inside().form) {
            (Value::Null, _) => Given::Null,
            (Value::Bytes(bytes), Form::Bytes) => Given::Bytes(bytes),
            _ => Given::Text(
                text(value, ty)
                    .map_err(|unfit| unfit.of(&format!("the value ${}", position + 1)))?,
            ),
        };
        made.push(one);
    }
    Ok(made)
}

/// The text form of a value that is not null for a place of this type.
pub(crate) fn text<'value>(value: &'value Value, ty: &Type) -> Result<Cow<'value, str>, Unfit> {
    let Some(text) = written(value, ty) else {
        let help = match (value, &ty.inside().form) {
            (Value::Text(_), Form::Json | Form::Jsonb) => {
                ": give a `Value`, which `json.parse(text)` makes of a text and `order.encode()` of \
                 a record"
            }
            _ => "",
        };
        if is_out_of_range(value, ty) {
            let is_array = matches!(value, Value::Items(_));
            let what = if is_array {
                "has a number"
            } else {
                "is a number"
            };
            let problem = format!("{what} that is too large or too small for `{}`", ty.name);
            return Err(Unfit::Input(problem));
        }
        return Err(Unfit::Type(format!(
            "is {}, which does not fit `{}`{help}",
            described(value),
            ty.name
        )));
    };
    if text.contains('\0') {
        let problem = "has a character with the number 0, which the text of Postgres cannot have";
        return Err(Unfit::Input(problem.to_owned()));
    }
    Ok(text)
}

/// Whether a value that does not fit is a whole number for a type of whole numbers, or an array in which only such
/// numbers do not fit.
fn is_out_of_range(value: &Value, ty: &Type) -> bool {
    let form = &ty.inside().form;
    if let (Value::Items(items), Form::Array(inner)) = (value, form) {
        let mut unfit = items.iter().filter(|item| element(item, inner).is_none());
        return unfit.all(|item| {
            // An array in an array has the same type.
            let is_array = matches!(item, Value::Items(_));
            is_out_of_range(item, if is_array { ty } else { inner })
        });
    }
    matches!(value, Value::Whole(_) | Value::Large(_))
        && matches!(form, Form::Int2 | Form::Int4 | Form::Int8 | Form::Oid)
}

/// The type of a value for people.
fn described(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Flag(_) => "a `Bool`",
        Value::Whole(_) | Value::Large(_) => "a whole number",
        Value::Float(_) => "a floating-point number",
        Value::Exact(_) => "a `Decimal`",
        Value::Text(_) => "a `String`",
        Value::Moment(_) => "a `Time`",
        Value::Id(_) => "a `Uuid`",
        Value::Document(_) => "a `Value`",
        Value::Bytes(_) => "bytes",
        Value::Items(_) => "an array with other elements",
        Value::Unread => "a value that was not read",
        Value::Day(_) => "a `Date`",
        Value::Hours(_) => "a `TimeOfDay`",
        Value::Shown { .. } => "a `LocalDateTime`",
        Value::Length(_) => "a `Duration`",
    }
}

/// The text form of a value, or `None` if it does not fit the type.
fn written<'value>(value: &'value Value, ty: &Type) -> Option<Cow<'value, str>> {
    let form = &ty.inside().form;
    if let Form::Array(element) = form {
        let Value::Items(items) = value else {
            return None;
        };
        return array(items, element).map(Cow::Owned);
    }
    let owned = match value {
        Value::Text(text) => return takes_text(form).then_some(Cow::Borrowed(text)),
        Value::Id(id) => return (*form == Form::Id).then_some(Cow::Borrowed(id)),
        Value::Exact(digits) => {
            return (*form == Form::Numeric).then_some(Cow::Borrowed(digits));
        }
        Value::Document(json) => {
            return matches!(form, Form::Json | Form::Jsonb).then_some(Cow::Borrowed(json));
        }
        Value::Flag(value) if *form == Form::Flag => value.to_string(),
        Value::Whole(number) if fits(*number, form) => number.to_string(),
        Value::Large(number) if *form == Form::Numeric => number.to_string(),
        Value::Float(number) if matches!(form, Form::Float4 | Form::Float8) => float(*number),
        Value::Moment(micros) if *form == Form::Moment => times::moment_text(*micros),
        Value::Day(day) if *form == Form::Day => times::day_text(*day),
        Value::Hours(micros) if *form == Form::Hours => {
            asterion_runtime_database::hours_text(*micros)
        }
        Value::Shown { day, micros } if *form == Form::Shown => times::shown_text(*day, *micros),
        Value::Length(micros) if *form == Form::Length => {
            asterion_runtime_database::length_text(0, 0, *micros)
        }
        Value::Bytes(bytes) if *form == Form::Bytes => hex(bytes),
        Value::Null
        | Value::Flag(_)
        | Value::Whole(_)
        | Value::Large(_)
        | Value::Float(_)
        | Value::Moment(_)
        | Value::Day(_)
        | Value::Hours(_)
        | Value::Shown { .. }
        | Value::Length(_)
        | Value::Bytes(_)
        | Value::Items(_)
        | Value::Unread => return None,
    };
    Some(Cow::Owned(owned))
}

/// Whether a whole number is one of a type.
fn fits(number: i64, form: &Form) -> bool {
    match form {
        Form::Int2 => i16::try_from(number).is_ok(),
        Form::Int4 => i32::try_from(number).is_ok(),
        Form::Oid => u32::try_from(number).is_ok(),
        Form::Int8 | Form::Numeric => true,
        Form::Flag
        | Form::Float4
        | Form::Float8
        | Form::Text
        | Form::Moment
        | Form::Day
        | Form::Hours
        | Form::Shown
        | Form::Length
        | Form::Id
        | Form::Json
        | Form::Jsonb
        | Form::Bytes
        | Form::Enum
        | Form::Array(_)
        | Form::Domain(_)
        | Form::Other => false,
    }
}

/// Whether text can stand for a value of a type: for text, for dates and times without a zone, and
/// for types that Asterion has no type for, such as `interval`, `inet`, and the enums of the
/// database.
fn takes_text(form: &Form) -> bool {
    match form {
        Form::Text
        | Form::Day
        | Form::Hours
        | Form::Shown
        | Form::Length
        | Form::Enum
        | Form::Other => true,
        Form::Flag
        | Form::Int2
        | Form::Int4
        | Form::Int8
        | Form::Oid
        | Form::Float4
        | Form::Float8
        | Form::Numeric
        | Form::Moment
        | Form::Id
        | Form::Json
        | Form::Jsonb
        | Form::Bytes
        | Form::Array(_)
        | Form::Domain(_) => false,
    }
}

/// The shortest text that gives the same number.
/// The texts that the server can have for a value that has more than one: the one that is sent to it, and the one that
/// it makes itself.
pub(crate) fn as_told(value: &Value) -> Vec<String> {
    match value {
        Value::Float(number) => vec![float(*number), number.to_string()],
        Value::Moment(micros) => vec![times::moment_text(*micros)],
        Value::Day(day) => vec![times::day_text(*day)],
        Value::Hours(micros) => vec![asterion_runtime_database::hours_text(*micros)],
        Value::Shown { day, micros } => vec![times::shown_text(*day, *micros)],
        Value::Length(micros) => vec![asterion_runtime_database::length_text(0, 0, *micros)],
        Value::Bytes(bytes) => vec![hex(bytes)],
        Value::Null
        | Value::Flag(_)
        | Value::Whole(_)
        | Value::Large(_)
        | Value::Exact(_)
        | Value::Text(_)
        | Value::Id(_)
        | Value::Document(_)
        | Value::Items(_)
        | Value::Unread => Vec::new(),
    }
}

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
    let mut written = String::with_capacity(2 + 2 * bytes.len());
    written.push_str("\\x");
    for byte in bytes {
        // Writing to a `String` cannot fail.
        write!(written, "{byte:02x}").ok();
    }
    written
}

/// `{"a b",NULL,c}`.
fn array(items: &[Value], ty: &Type) -> Option<String> {
    let texts: Option<Vec<String>> = items.iter().map(|item| element(item, ty)).collect();
    Some(arrays::braces(&texts?))
}

/// An element of an array, in quotes if it would mean something else without them.
pub(super) fn element(item: &Value, ty: &Type) -> Option<String> {
    if *item == Value::Null {
        return Some("NULL".to_owned());
    }
    if let Value::Items(items) = item {
        return array(items, ty);
    }
    let text = written(item, ty)?;
    let is_special = |character: char| {
        matches!(character, '{' | '}' | '"' | ',' | '\\' | '\u{b}') || character.is_whitespace()
    };
    if text.is_empty() || text.eq_ignore_ascii_case("null") || text.contains(is_special) {
        let text = text.replace('\\', "\\\\").replace('"', "\\\"");
        return Some(format!("\"{text}\""));
    }
    Some(text.into_owned())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use asterion_runtime_database::{Problem, Value};

    use super::super::types::{self, Type};
    use super::given;
    use crate::wire::Given;

    /// The type with this name.
    fn ty(name: &str) -> Arc<Type> {
        let mut all = types::built_in().into_iter();
        all.find(|numbered| numbered.ty.name == name).unwrap().ty
    }

    fn sent(value: Value, name: &str) -> Option<String> {
        match given(&[value], &[ty(name)]).ok()?.pop()? {
            Given::Text(text) => Some(text.into_owned()),
            Given::Null | Given::Bytes(_) => None,
        }
    }

    // [PRG-28]
    #[test]
    fn a_value_is_sent_only_where_its_type_fits() {
        assert_eq!(sent(Value::Whole(7), "int2").as_deref(), Some("7"));
        assert_eq!(sent(Value::Whole(70_000), "int2"), None);
        assert_eq!(sent(Value::Whole(7), "text"), None);
        assert_eq!(sent(Value::Whole(7), "numeric").as_deref(), Some("7"));
        assert_eq!(sent(Value::Text("7".into()), "int4"), None);
        let day = Value::Text("2026-12-21".into());
        assert_eq!(sent(day, "date").as_deref(), Some("2026-12-21"));
        assert_eq!(sent(Value::Float(0.1), "float8").as_deref(), Some("1e-1"));
        let infinite = sent(Value::Float(f64::NEG_INFINITY), "float4");
        assert_eq!(infinite.as_deref(), Some("-Infinity"));
        assert_eq!(sent(Value::Float(0.1), "numeric"), None);
        let large = sent(Value::Large(u64::MAX), "numeric");
        assert_eq!(large.as_deref(), Some("18446744073709551615"));
        assert_eq!(sent(Value::Unread, "text"), None);
        assert_eq!(sent(Value::Text("a\0".into()), "text"), None);
    }

    // [PRG-221]
    #[test]
    fn a_value_that_cannot_be_kept_is_no_mistake_of_the_program() {
        let refused = |value, name| given(&[value], &[ty(name)]).unwrap_err();
        let inputs = [
            refused(Value::Text("a\0".into()), "text"),
            refused(Value::Whole(70_000), "int2"),
            refused(Value::Large(1 << 63), "int8"),
            refused(
                Value::Items(vec![Value::Null, Value::Whole(1), Value::Large(1 << 63)]),
                "int8[]",
            ),
        ];
        for problem in inputs {
            assert!(matches!(problem, Problem::BadInput(_)), "{problem:?}");
        }
        let mistakes = [
            refused(Value::Text("7".into()), "int4"),
            refused(Value::Whole(7), "text"),
            refused(Value::Large(1 << 63), "text"),
            refused(
                Value::Items(vec![Value::Large(1 << 63), Value::Flag(true)]),
                "int8[]",
            ),
        ];
        for problem in mistakes {
            assert!(matches!(problem, Problem::BadValue(_)), "{problem:?}");
        }
    }

    // [PRG-28]
    #[test]
    fn an_array_keeps_quotes_commas_and_nulls_apart() {
        let items = vec![
            Value::Text("a,b".into()),
            Value::Null,
            Value::Text("NULL".into()),
            Value::Text("say \"\\\"}".into()),
            Value::Text("plain".into()),
            Value::Text(String::new()),
        ];
        let written = sent(Value::Items(items), "text[]");
        assert_eq!(
            written.as_deref(),
            Some(r#"{"a,b",NULL,"NULL","say \"\\\"}",plain,""}"#)
        );
        let bytes = Value::Items(vec![Value::Bytes(vec![0, 171])]);
        let written = sent(bytes, "bytea[]");
        assert_eq!(written.as_deref(), Some(r#"{"\\x00ab"}"#));
        let mixed = Value::Items(vec![Value::Whole(1)]);
        assert_eq!(sent(mixed, "text[]"), None);
    }

    // [PRG-126]
    #[test]
    fn the_message_names_the_place_and_the_type_and_not_the_value() {
        let values = [Value::Whole(1), Value::Whole(4_111_111_111_111_111)];
        let found = given(&values, &[ty("int4"), ty("int4")]);
        let message = "the value $2 is a number that is too large or too small for `int4`";
        assert_eq!(found, Err(Problem::BadInput(message.into())));
        let text = [Value::Text("{}".into())];
        let found = given(&text, &[ty("jsonb")]);
        assert!(matches!(found, Err(Problem::BadValue(text)) if text.contains("json.parse(text)")));
        let found = given(&values, &[]);
        assert!(matches!(found, Err(Problem::BadValue(text)) if text.contains("quotes")));
    }
}
