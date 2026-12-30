//! Which number types read the JSON of which others (PRG-26).

/// The whole numbers, with their smallest and largest values. The JSON of each is a number (PRG-298).
fn range(name: &str) -> Option<(i128, i128)> {
    Some(match name {
        "i8" => (i8::MIN.into(), i8::MAX.into()),
        "i16" => (i16::MIN.into(), i16::MAX.into()),
        "i32" => (i32::MIN.into(), i32::MAX.into()),
        "i64" => (i64::MIN.into(), i64::MAX.into()),
        "u8" => (0, u8::MAX.into()),
        "u16" => (0, u16::MAX.into()),
        "u32" => (0, u32::MAX.into()),
        "u64" => (0, u64::MAX.into()),
        // As an `f64` of JavaScript has them.
        "usize" => (0, 9_007_199_254_740_991),
        _ => return None,
    })
}

/// Whether the number type `reader` reads every value that `writer` writes, with all of its digits.
pub(crate) fn is_wider(reader: &str, writer: &str) -> bool {
    match (reader, range(reader), range(writer)) {
        (_, Some((low, high)), Some((from, to))) => low <= from && to <= high,
        ("Decimal", _, Some(_)) => true,
        ("f64", _, Some((_, to))) => to <= 9_007_199_254_740_991,
        ("f64", _, None) => writer == "f32",
        _ => false,
    }
}
