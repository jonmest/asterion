//! Which number types read the JSON of which others (PRG-26).

/// The whole numbers whose JSON is a number, with their smallest and largest values (TYP-26).
fn range(name: &str) -> Option<(i64, i64)> {
    Some(match name {
        "i8" => (-128, 127),
        "i16" => (-32_768, 32_767),
        "i32" => (-2_147_483_648, 2_147_483_647),
        "u8" => (0, 255),
        "u16" => (0, 65_535),
        "u32" => (0, 4_294_967_295),
        _ => return None,
    })
}

/// Whether the number type `reader` reads every value that `writer` writes. `i64` and `u64` are
/// text in JSON, and read a number up to 2^53 - 1 as well (TYP-26).
pub(crate) fn is_wider(reader: &str, writer: &str) -> bool {
    let written = range(writer);
    match (reader, range(reader), written) {
        (_, Some((low, high)), Some((from, to))) => low <= from && to <= high,
        ("i64" | "f64", _, Some(_)) => true,
        ("u64", _, Some((from, _))) => from >= 0,
        ("f64", _, None) => writer == "f32",
        _ => false,
    }
}
