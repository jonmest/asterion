//! Values that the server sends, in its binary form.

use asterion_runtime_database::Value;

use super::types::{Form, Type};
use super::{arrays, numeric, times};

/// Reads a value, or gives back `None` if the bytes are not one of the type.
pub(crate) fn value(ty: &Type, raw: &[u8]) -> Option<Value> {
    Some(match &ty.form {
        Form::Flag => Value::Flag(raw != [0]),
        Form::Int2 => Value::Whole(i16::from_be_bytes(raw.try_into().ok()?).into()),
        Form::Int4 => Value::Whole(i32::from_be_bytes(raw.try_into().ok()?).into()),
        Form::Int8 => Value::Whole(i64::from_be_bytes(raw.try_into().ok()?)),
        Form::Oid => Value::Whole(u32::from_be_bytes(raw.try_into().ok()?).into()),
        Form::Float4 => Value::Float(f32::from_be_bytes(raw.try_into().ok()?).into()),
        Form::Float8 => Value::Float(f64::from_be_bytes(raw.try_into().ok()?)),
        Form::Numeric => Value::Exact(numeric::digits(raw)?),
        Form::Text | Form::Enum | Form::Other => Value::Text(text(raw)?),
        Form::Moment => times::moment(i64::from_be_bytes(raw.try_into().ok()?)),
        Form::Day => times::day(i32::from_be_bytes(raw.try_into().ok()?)),
        Form::Hours => times::hours(i64::from_be_bytes(raw.try_into().ok()?)),
        Form::Shown => times::shown(i64::from_be_bytes(raw.try_into().ok()?)),
        Form::Length => times::length(raw)?,
        Form::Id => Value::Id(uuid(raw)?),
        Form::Json => Value::Document(text(raw)?),
        // The first byte is the version of the form, and the only one is 1.
        Form::Jsonb => Value::Document(text(raw.strip_prefix(&[1])?)?),
        Form::Bytes => Value::Bytes(raw.to_vec()),
        Form::Array(element) => arrays::read(element, raw)?,
        Form::Domain(inside) => value(inside, raw)?,
    })
}

/// A value that came as text, because its type has a binary form that this client does not read. An array of such a
/// type is one whose elements are texts.
pub(crate) fn from_text(ty: &Type, text: String) -> Value {
    if let Form::Array(_) = &ty.inside().form
        && let Some(items) = arrays::from_text(&text)
    {
        return Value::Items(items);
    }
    Value::Text(text)
}

/// Text, if it is one: a database without an encoding can hold any bytes.
pub(crate) fn text(raw: &[u8]) -> Option<String> {
    str::from_utf8(raw).ok().map(str::to_owned)
}

/// The digits of a `uuid` with `-` between the groups.
fn uuid(raw: &[u8]) -> Option<String> {
    let number = u128::from_be_bytes(raw.try_into().ok()?);
    let digits = format!("{number:032x}");
    let groups = [0..8, 8..12, 12..16, 16..20, 20..32];
    let groups: Option<Vec<&str>> = groups.into_iter().map(|group| digits.get(group)).collect();
    Some(groups?.join("-"))
}

#[cfg(test)]
mod tests {
    use asterion_runtime_database::Value;

    use super::super::types::{Form, Type};
    use super::value;

    // [PRG-28]
    #[test]
    fn values_are_read_by_their_type() {
        let read = |form: Form, raw: &[u8]| {
            let ty = Type {
                name: String::new(),
                form,
            };
            value(&ty, raw)
        };
        assert_eq!(read(Form::Flag, &[1]), Some(Value::Flag(true)));
        assert_eq!(read(Form::Int2, &[255, 255]), Some(Value::Whole(-1)));
        assert_eq!(read(Form::Int4, &[0, 0, 1, 0]), Some(Value::Whole(256)));
        assert_eq!(read(Form::Int4, &[0, 0]), None);
        let most = Some(Value::Whole(4_294_967_295));
        assert_eq!(read(Form::Oid, &[255; 4]), most);
        let half = Some(Value::Float(0.5));
        assert_eq!(read(Form::Float4, &0.5_f32.to_be_bytes()), half);
        assert_eq!(read(Form::Float8, &0.5_f64.to_be_bytes()), half);
        assert_eq!(read(Form::Text, b"a"), Some(Value::Text("a".into())));
        assert_eq!(read(Form::Text, b"\xff"), None);
        let empty = Some(Value::Document("{}".into()));
        assert_eq!(read(Form::Jsonb, b"\x01{}"), empty);
        assert_eq!(read(Form::Jsonb, b"\x02{}"), None);
        assert_eq!(read(Form::Bytes, &[0, 9]), Some(Value::Bytes(vec![0, 9])));
        let id = "00010203-0405-0607-0809-0a0b0c0d0e0f";
        let raw: Vec<u8> = (0..16).collect();
        assert_eq!(read(Form::Id, &raw), Some(Value::Id(id.into())));
    }
}
