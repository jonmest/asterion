//! Values that the server sends, in its binary form.

use std::error::Error;
use std::fmt::Write as _;

use asterion_runtime_database::Value;
use tokio_postgres::types::{FromSql, Kind, Type};

use super::times;

/// A value that the server sent.
pub(crate) struct Received(pub(crate) Value);

impl<'raw> FromSql<'raw> for Received {
    fn from_sql(ty: &Type, raw: &'raw [u8]) -> Result<Received, Box<dyn Error + Sync + Send>> {
        // Bytes that are not of the type are not read either.
        Ok(Received(value(ty, raw).unwrap_or(Value::Unread)))
    }

    fn from_sql_null(_: &Type) -> Result<Received, Box<dyn Error + Sync + Send>> {
        Ok(Received(Value::Null))
    }

    fn accepts(_: &Type) -> bool {
        true
    }
}

/// The name of a type for people: `int4`, or `int4[]` for an array.
pub(crate) fn kind(ty: &Type) -> String {
    if let Kind::Array(element) = ty.kind() {
        format!("{}[]", kind(element))
    } else {
        ty.name().to_owned()
    }
}

/// Reads a value, or gives back `None` if the bytes are not one of the type.
fn value(ty: &Type, raw: &[u8]) -> Option<Value> {
    if let Kind::Array(element) = ty.kind() {
        return items(element, raw);
    }
    if let Kind::Domain(inside) = ty.kind() {
        return value(inside, raw);
    }
    if let Kind::Enum(_) = ty.kind() {
        return text(raw).map(Value::Text);
    }
    match ty.name() {
        "bool" => Some(Value::Flag(raw != [0])),
        "int2" => Some(Value::Whole(
            i16::from_be_bytes(raw.try_into().ok()?).into(),
        )),
        "int4" => Some(Value::Whole(
            i32::from_be_bytes(raw.try_into().ok()?).into(),
        )),
        "int8" => Some(Value::Whole(i64::from_be_bytes(raw.try_into().ok()?))),
        "oid" => Some(Value::Whole(
            u32::from_be_bytes(raw.try_into().ok()?).into(),
        )),
        "float4" => Some(Value::Float(
            f32::from_be_bytes(raw.try_into().ok()?).into(),
        )),
        "float8" => Some(Value::Float(f64::from_be_bytes(raw.try_into().ok()?))),
        "numeric" => numeric(raw).map(Value::Exact),
        "text" | "varchar" | "bpchar" | "name" | "char" | "citext" | "unknown" => {
            text(raw).map(Value::Text)
        }
        "timestamptz" => {
            let micros = i64::from_be_bytes(raw.try_into().ok()?);
            times::from_postgres(micros).map(Value::Moment)
        }
        "date" => times::day_from_postgres(i32::from_be_bytes(raw.try_into().ok()?)),
        "time" => times::hours_from_postgres(i64::from_be_bytes(raw.try_into().ok()?)),
        "timestamp" => times::shown_from_postgres(i64::from_be_bytes(raw.try_into().ok()?)),
        "uuid" => uuid(raw).map(Value::Id),
        "json" => text(raw).map(Value::Document),
        // The first byte is the version of the form, and the only one is 1.
        "jsonb" => text(raw.strip_prefix(&[1])?).map(Value::Document),
        "bytea" => Some(Value::Bytes(raw.to_vec())),
        _ => None,
    }
}

fn text(raw: &[u8]) -> Option<String> {
    String::from_utf8(raw.to_vec()).ok()
}

/// The first four bytes as a number, and the rest.
fn number(raw: &[u8]) -> Option<(i32, &[u8])> {
    let (first, rest) = raw.split_first_chunk::<4>()?;
    Some((i32::from_be_bytes(*first), rest))
}

/// The first two bytes as a number, and the rest.
fn short(raw: &[u8]) -> Option<(i16, &[u8])> {
    let (first, rest) = raw.split_first_chunk::<2>()?;
    Some((i16::from_be_bytes(*first), rest))
}

/// The elements of an array with one dimension, or with none, as an empty one has.
fn items(element: &Type, raw: &[u8]) -> Option<Value> {
    let (dimensions, rest) = number(raw)?;
    if dimensions == 0 {
        return Some(Value::Items(Vec::new()));
    }
    if dimensions != 1 {
        return None;
    }
    // Whether there are nulls, the type of the elements, their number, and the first position.
    let (_, rest) = number(rest)?;
    let (_, rest) = number(rest)?;
    let (count, rest) = number(rest)?;
    let (_, mut rest) = number(rest)?;
    let mut found = Vec::new();
    for _ in 0..count {
        let (length, after) = number(rest)?;
        rest = after;
        let Ok(length) = usize::try_from(length) else {
            // The length -1 stands for null.
            found.push(Value::Null);
            continue;
        };
        let (content, after) = rest.split_at_checked(length)?;
        rest = after;
        found.push(value(element, content)?);
    }
    Some(Value::Items(found))
}

/// The digits of a `numeric`: groups of four digits, the place of the first group, the sign, and
/// the number of digits after the point.
fn numeric(raw: &[u8]) -> Option<String> {
    let (_, rest) = short(raw)?;
    let (first, rest) = short(rest)?;
    let (sign, rest) = short(rest)?;
    let (places, mut rest) = short(rest)?;
    let mut groups = Vec::new();
    while !rest.is_empty() {
        let (group, after) = short(rest)?;
        groups.push(group);
        rest = after;
    }
    let sign = match sign.cast_unsigned() {
        0x0000 => "",
        0x4000 => "-",
        0xC000 => return Some("NaN".to_owned()),
        0xD000 => return Some("Infinity".to_owned()),
        _ => return Some("-Infinity".to_owned()),
    };
    let group = |place: i16| {
        let position = usize::try_from(i32::from(first) - i32::from(place)).ok();
        position
            .and_then(|position| groups.get(position))
            .copied()
            .unwrap_or(0)
    };
    let mut whole = String::new();
    for place in (0..=first.max(0)).rev() {
        write!(whole, "{:04}", group(place)).ok()?;
    }
    let whole = whole.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let places = usize::try_from(places).ok()?;
    if places == 0 {
        return Some(format!("{sign}{whole}"));
    }
    let mut after = String::new();
    let mut place = -1;
    while after.len() < places {
        write!(after, "{:04}", group(place)).ok()?;
        place -= 1;
    }
    after.truncate(places);
    Some(format!("{sign}{whole}.{after}"))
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
    use tokio_postgres::types::Type;

    use super::{kind, value};

    /// The bytes of a `numeric`.
    fn numeric(groups: &[i16], first: i16, sign: u16, places: i16) -> Option<Value> {
        let count = i16::try_from(groups.len()).unwrap_or(0);
        let head = [count, first, sign.cast_signed(), places];
        let raw: Vec<u8> = head
            .iter()
            .chain(groups)
            .flat_map(|number| number.to_be_bytes())
            .collect();
        value(&Type::NUMERIC, &raw)
    }

    /// The digits of a `numeric` that was read.
    fn digits(value: Option<Value>) -> Option<String> {
        if let Some(Value::Exact(digits)) = value {
            Some(digits)
        } else {
            None
        }
    }

    // [PRG-28]
    #[test]
    fn a_numeric_keeps_its_digits() {
        assert_eq!(digits(numeric(&[], 0, 0, 0)).as_deref(), Some("0"));
        assert_eq!(digits(numeric(&[], 0, 0, 2)).as_deref(), Some("0.00"));
        assert_eq!(
            digits(numeric(&[12, 5000], 0, 0, 2)).as_deref(),
            Some("12.50")
        );
        assert_eq!(
            digits(numeric(&[1], 1, 0x4000, 0)).as_deref(),
            Some("-10000")
        );
        assert_eq!(
            digits(numeric(&[1, 2345, 6789], 1, 0, 3)).as_deref(),
            Some("12345.678")
        );
        assert_eq!(
            digits(numeric(&[7], -2, 0, 8)).as_deref(),
            Some("0.00000007")
        );
        assert_eq!(digits(numeric(&[], 0, 0xC000, 0)).as_deref(), Some("NaN"));
    }

    // [PRG-28]
    #[test]
    fn values_are_read_by_their_type() {
        let read = |ty: &Type, raw: &[u8]| value(ty, raw);
        assert_eq!(read(&Type::BOOL, &[1]), Some(Value::Flag(true)));
        assert_eq!(read(&Type::INT2, &[255, 255]), Some(Value::Whole(-1)));
        assert_eq!(read(&Type::INT4, &[0, 0, 1, 0]), Some(Value::Whole(256)));
        assert_eq!(read(&Type::INT4, &[0, 0]), None);
        assert_eq!(
            read(&Type::OID, &[255; 4]),
            Some(Value::Whole(4_294_967_295))
        );
        let half = Some(Value::Float(0.5));
        assert_eq!(read(&Type::FLOAT4, &0.5_f32.to_be_bytes()), half);
        assert_eq!(read(&Type::FLOAT8, &0.5_f64.to_be_bytes()), half);
        assert_eq!(read(&Type::TEXT, b"a"), Some(Value::Text("a".into())));
        assert_eq!(
            read(&Type::JSONB, b"\x01{}"),
            Some(Value::Document("{}".into()))
        );
        assert_eq!(read(&Type::BYTEA, &[0, 9]), Some(Value::Bytes(vec![0, 9])));
        let id = "00010203-0405-0607-0809-0a0b0c0d0e0f";
        let raw: Vec<u8> = (0..16).collect();
        assert_eq!(read(&Type::UUID, &raw), Some(Value::Id(id.into())));
        assert_eq!(read(&Type::INTERVAL, &[0; 16]), None);
    }

    // [PRG-28]
    #[test]
    fn an_array_has_its_elements_and_nulls() {
        let numbers = [1_i32, 1, 23, 3, 1, 4, 7, -1, 4, 8];
        let raw: Vec<u8> = numbers
            .iter()
            .flat_map(|number| number.to_be_bytes())
            .collect();
        let expected = vec![Value::Whole(7), Value::Null, Value::Whole(8)];
        assert_eq!(value(&Type::INT4_ARRAY, &raw), Some(Value::Items(expected)));
        assert_eq!(
            value(&Type::INT4_ARRAY, &[0; 12]),
            Some(Value::Items(Vec::new()))
        );
        assert_eq!(value(&Type::INT4_ARRAY, &[0, 0, 0, 2]), None);
        assert_eq!(kind(&Type::INT4_ARRAY), "int4[]");
    }
}
