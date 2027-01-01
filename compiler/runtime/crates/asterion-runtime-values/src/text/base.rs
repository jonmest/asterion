//! Text objects: their count, shape, length in bytes, and then the bytes in UTF-8.

use std::fmt::Write;
use std::str;

use asterion_abi::{Kind, LENGTH, SHAPE, Shape, TEXT_BYTES};
use asterion_runtime_objects::{memory, objects, upward};

/// New text with these bytes.
#[must_use]
pub fn new(text: &str) -> u64 {
    from_bytes(text.as_bytes())
}

/// New text with these bytes, which are ASCII that the caller built.
#[must_use]
pub fn from_ascii(bytes: &[u8]) -> u64 {
    from_bytes(bytes)
}

/// New text with these bytes, which are UTF-8.
pub(crate) fn from_bytes(bytes: &[u8]) -> u64 {
    let Ok(length) = u64::try_from(bytes.len()) else {
        upward::panic(TOO_LONG)
    };
    let Some(size) = length.checked_add(u64::try_from(TEXT_BYTES).unwrap_or_default()) else {
        upward::panic(TOO_LONG)
    };
    let object = objects::allocate_here(size);
    objects::write_plain_header(object, Kind::Text, 1);
    memory::write(object, SHAPE, text_shape(0));
    memory::write(object, LENGTH, length);
    if !bytes.is_empty() {
        put(object, 0, bytes);
    }
    object
}

/// New text with the bytes of these parts after each other, or `None` if there is no memory.
pub(crate) fn try_from_parts(parts: &[&[u8]]) -> Option<u64> {
    let mut total = 0u64;
    for part in parts {
        total = total.checked_add(u64::try_from(part.len()).ok()?)?;
    }
    let object = try_text(total)?;
    let mut at = 0usize;
    for part in parts {
        if !part.is_empty() {
            put(object, at, part);
            at = at.checked_add(part.len())?;
        }
    }
    Some(object)
}

/// New text with the bytes of these parts after each other, which together are UTF-8: one object,
/// and each byte copied once.
pub(crate) fn from_parts(parts: &[&[u8]]) -> u64 {
    match try_from_parts(parts) {
        Some(text) => text,
        None => upward::panic(TOO_LONG),
    }
}

/// A new text with `length` bytes, which `write` fills with UTF-8.
pub(crate) fn with_bytes(length: usize, write: impl FnOnce(&mut [u8])) -> u64 {
    let Some(object) = try_text(u64::try_from(length).unwrap_or(u64::MAX)) else {
        upward::panic(TOO_LONG)
    };
    let bytes = memory::bytes_mut(object, TEXT_BYTES, length);
    write(bytes);
    object
}

/// A new text object with room for `length` bytes, or `None` if it cannot be made.
pub(crate) fn try_text(length: u64) -> Option<u64> {
    let head = u64::try_from(TEXT_BYTES).ok()?;
    let object = objects::try_allocate(length.checked_add(head)?)?;
    objects::write_plain_header(object, Kind::Text, 1);
    memory::write(object, SHAPE, text_shape(0));
    memory::write(object, LENGTH, length);
    Some(object)
}

/// Copies `bytes` into a new text object at a byte position after its start.
pub(crate) fn put(object: u64, at: usize, bytes: &[u8]) {
    let start = usize::try_from(TEXT_BYTES)
        .unwrap_or_default()
        .saturating_add(at);
    memory::copy_at(object, start, bytes);
}

/// Writes `pattern` into a new text object at `at`, until `total` bytes are filled.
pub(crate) fn repeat_into(object: u64, at: usize, pattern: &[u8], total: usize) {
    if total == 0 || pattern.is_empty() {
        return;
    }
    let first = pattern.len().min(total);
    let first_bytes = pattern.get(..first).unwrap_or_default();
    put(object, at, first_bytes);
    let start = usize::try_from(TEXT_BYTES)
        .unwrap_or_default()
        .saturating_add(at);
    let mut written = first;
    while written < total {
        let take = written.min(total - written);
        memory::copy_within(object, start, start.saturating_add(written), take);
        written = written.saturating_add(take);
    }
}

/// Another reference to the same text, which never changes.
pub(crate) fn shared(text: u64) -> u64 {
    objects::retain(text);
    text
}

/// The bytes of text, which the caller borrows.
#[must_use]
pub fn bytes<'text>(text: u64) -> &'text [u8] {
    let length = usize::try_from(memory::read(text, LENGTH)).unwrap_or(0);
    memory::bytes(text, TEXT_BYTES, length)
}

/// The text as a borrowed Rust string.
#[must_use]
pub fn as_str<'text>(text: u64) -> &'text str {
    // SAFETY: every text object is made from valid UTF-8: `new` takes a `str`, and the other
    // constructors copy slices of such text or validate the bytes in `from_bytes_array`.
    unsafe { str::from_utf8_unchecked(bytes(text)) }
}

/// The text as a Rust string.
#[must_use]
pub fn string(text: u64) -> String {
    as_str(text).to_owned()
}

/// The message of a panic for text that would be too long (TYP-62).
pub const TOO_LONG: &str = "the text is too long";

/// The character with this Unicode scalar value, or the replacement character.
pub(crate) fn character(code: u64) -> char {
    u32::try_from(code)
        .ok()
        .and_then(char::from_u32)
        .unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// Texts after each other, as new text. When all but one are empty, the one is shared: no copy.
#[must_use]
pub fn join_all<const COUNT: usize>(texts: [u64; COUNT]) -> u64 {
    let mut only = None;
    for text in texts {
        if !bytes(text).is_empty() {
            if only.is_some() {
                return from_parts(&texts.map(bytes));
            }
            only = Some(text);
        }
    }
    if let Some(text) = only {
        return shared(text);
    }
    match texts.first() {
        Some(text) => shared(*text),
        None => from_bytes(&[]),
    }
}

/// [`join_all`] of two texts, which takes the reference to the first one, and changes the text itself if that was the only one
/// and it has the room. A text that grows gets more room than it needs, so that a loop that adds to it takes
/// a time that fits what it adds. The shape has the room in bytes, or 0 for a text that never grew.
#[must_use]
pub fn append_owned(text: u64, more: u64) -> u64 {
    let (old, added) = (bytes(text).len(), bytes(more).len());
    let Some(total) = old.checked_add(added) else {
        upward::panic(TOO_LONG)
    };
    if text != more && objects::is_only(text) {
        let room = Shape::from_legacy(memory::read(text, SHAPE)).map_or(0, |shape| shape.fields);
        if usize::try_from(room).is_ok_and(|room| total <= room) {
            put(text, old, bytes(more));
            memory::write(text, LENGTH, u64::try_from(total).unwrap_or(u64::MAX));
            return text;
        }
    }
    let room = u32::try_from(total.saturating_mul(2).max(SMALLEST_ROOM)).unwrap_or(0);
    let roomy = u64::from(room).max(u64::try_from(total).unwrap_or(u64::MAX));
    let Some(object) = try_text(roomy) else {
        upward::panic(TOO_LONG)
    };
    memory::write(object, SHAPE, text_shape(room));
    memory::write(object, LENGTH, u64::try_from(total).unwrap_or(u64::MAX));
    put(object, 0, bytes(text));
    put(object, old, bytes(more));
    objects::release(text);
    object
}

/// A text that is being added to, with room for a known number of bytes. It changes the text itself
/// when `reuse` is true and nothing else has it, and otherwise copies it once into a larger object.
pub(crate) struct Appending {
    text: u64,
    length: usize,
    room: u32,
    old: Option<u64>,
}

impl Appending {
    /// Makes room for `added` more bytes in `text`, which it takes over.
    pub(crate) fn new(text: u64, added: usize, reuse: bool) -> Self {
        let old = bytes(text).len();
        let Some(total) = old.checked_add(added) else {
            upward::panic(TOO_LONG)
        };
        let room = Shape::from_legacy(memory::read(text, SHAPE)).map_or(0, |shape| shape.fields);
        if reuse && objects::is_only(text) && usize::try_from(room).is_ok_and(|room| total <= room)
        {
            return Self {
                text,
                length: old,
                room,
                old: None,
            };
        }
        let room = u32::try_from(total.saturating_mul(2).max(SMALLEST_ROOM)).unwrap_or(0);
        let roomy = u64::from(room).max(u64::try_from(total).unwrap_or(u64::MAX));
        let Some(object) = try_text(roomy) else {
            upward::panic(TOO_LONG)
        };
        if old > 0 {
            put(object, 0, bytes(text));
        }
        Self {
            text: object,
            length: old,
            room,
            old: Some(text),
        }
    }

    /// Adds bytes, which stay in the room that `new` made.
    pub(crate) fn add(&mut self, added: &[u8]) {
        put(self.text, self.length, added);
        self.length = self.length.saturating_add(added.len());
    }

    /// The text, and it lets go of the old one if it made a new one.
    pub(crate) fn done(self) -> u64 {
        if let Some(old) = self.old {
            memory::write(self.text, SHAPE, text_shape(self.room));
            objects::release(old);
        }
        memory::write(
            self.text,
            LENGTH,
            u64::try_from(self.length).unwrap_or(u64::MAX),
        );
        self.text
    }
}

/// The least room of a text that grows, in bytes.
const SMALLEST_ROOM: usize = 40;

/// The shape of a text with this room.
pub(crate) fn text_shape(room: u32) -> u64 {
    let shape = Shape {
        kind: Kind::Text,
        tag: 0,
        fields: room,
    };
    shape.legacy_word()
}

/// Where `part` first appears in `text`, in a time that fits both lengths. An empty part appears at the
/// start.
#[must_use]
pub fn find(text: &str, part: &str) -> Option<usize> {
    let haystack = text.as_bytes();
    let needle = part.as_bytes();
    if needle.len() > haystack.len() {
        return None;
    }
    match needle {
        [] => Some(0),
        [byte] => find_byte(haystack, *byte),
        _ if haystack.len() <= SHORT_FIND => find_short(haystack, needle),
        _ => text.find(part),
    }
}

/// Where `part` last appears in `text`. An empty part appears at the end.
#[must_use]
pub fn rfind(text: &str, part: &str) -> Option<usize> {
    let haystack = text.as_bytes();
    let needle = part.as_bytes();
    if needle.len() > haystack.len() {
        return None;
    }
    match needle {
        [] => Some(haystack.len()),
        [byte] => rfind_byte(haystack, *byte),
        _ if haystack.len() <= SHORT_FIND => rfind_short(haystack, needle),
        _ => text.rfind(part),
    }
}

/// How long a text may be for a search to walk its bytes instead of preparing a longer one.
pub(crate) const SHORT_FIND: usize = 128;

/// Where a part of more than one byte first appears in a short text.
fn find_short(text: &[u8], part: &[u8]) -> Option<usize> {
    let [first, ..] = part else {
        return Some(0);
    };
    let last = text.len().checked_sub(part.len())?;
    let mut at = 0usize;
    while let Some(candidates) = text.get(at..=last) {
        let offset = find_byte(candidates, *first)?;
        let found = at.checked_add(offset)?;
        if text.get(found..)?.starts_with(part) {
            return Some(found);
        }
        at = found.checked_add(1)?;
    }
    None
}

/// Where a part of more than one byte last appears in a short text.
fn rfind_short(text: &[u8], part: &[u8]) -> Option<usize> {
    let [first, ..] = part else {
        return Some(text.len());
    };
    let mut last = text.len().checked_sub(part.len())?;
    loop {
        let candidates = text.get(..=last)?;
        let found = rfind_byte(candidates, *first)?;
        if text.get(found..)?.starts_with(part) {
            return Some(found);
        }
        last = found.checked_sub(1)?;
    }
}

/// The first place of one byte, eight bytes at a time. The subtraction puts the highest bit of a byte
/// up when its bits were zero in `wanted ^ bytes`.
#[must_use]
pub(crate) fn find_byte(text: &[u8], wanted: u8) -> Option<usize> {
    let (chunks, rest) = text.as_chunks::<8>();
    let pattern = u64::from_ne_bytes([wanted; 8]);
    for (position, chunk) in chunks.iter().enumerate() {
        let difference = u64::from_ne_bytes(*chunk) ^ pattern;
        let has_zero =
            difference.wrapping_sub(0x0101_0101_0101_0101) & !difference & 0x8080_8080_8080_8080;
        if has_zero != 0
            && let Some(within) = chunk.iter().position(|byte| *byte == wanted)
        {
            return position.checked_mul(8)?.checked_add(within);
        }
    }
    let start = chunks.len().checked_mul(8)?;
    rest.iter()
        .position(|byte| *byte == wanted)
        .and_then(|within| start.checked_add(within))
}

/// The last place of one byte, eight bytes at a time.
fn rfind_byte(text: &[u8], wanted: u8) -> Option<usize> {
    let (chunks, rest) = text.as_chunks::<8>();
    let start = chunks.len().checked_mul(8)?;
    if let Some(within) = rest.iter().rposition(|byte| *byte == wanted) {
        return start.checked_add(within);
    }
    let pattern = u64::from_ne_bytes([wanted; 8]);
    for (position, chunk) in chunks.iter().enumerate().rev() {
        let difference = u64::from_ne_bytes(*chunk) ^ pattern;
        let has_zero =
            difference.wrapping_sub(0x0101_0101_0101_0101) & !difference & 0x8080_8080_8080_8080;
        if has_zero != 0
            && let Some(within) = chunk.iter().rposition(|byte| *byte == wanted)
        {
            return position.checked_mul(8)?.checked_add(within);
        }
    }
    None
}

/// How many times one byte appears in a text, eight bytes at a time. Adding 127 to the
/// seven low bits of each byte sets its high bit if one of them is nonzero, without a carry into
/// the next byte.
pub(crate) fn count_byte(text: &[u8], wanted: u8) -> u64 {
    let pattern = u64::from_ne_bytes([wanted; 8]);
    let (chunks, rest) = text.as_chunks::<8>();
    let mut count = 0u64;
    for chunk in chunks {
        let difference = u64::from_ne_bytes(*chunk) ^ pattern;
        let low = difference & 0x7f7f_7f7f_7f7f_7f7f;
        let high = low.wrapping_add(0x7f7f_7f7f_7f7f_7f7f) | difference;
        let zeros = !high & 0x8080_8080_8080_8080;
        count = count.saturating_add(u64::from(zeros.count_ones()));
    }
    let rest = rest.iter().filter(|byte| **byte == wanted).count();
    count.saturating_add(u64::try_from(rest).unwrap_or(0))
}

/// The text with every part, which is not empty, changed to `by`, from the left.
#[must_use]
pub fn replace(text: u64, part: u64, by: u64) -> u64 {
    match try_replace(text, as_str(part), bytes(by)) {
        Some(text) => text,
        None => upward::panic(TOO_LONG),
    }
}

/// The same, or `None` if the text cannot be that long.
fn try_replace(text: u64, part: &str, by: &[u8]) -> Option<u64> {
    if part.is_empty() {
        return Some(shared(text));
    }
    let source = as_str(text);
    let mut pieces: Vec<&[u8]> = Vec::new();
    let mut start = 0usize;
    while let Some(found) = source.get(start..).and_then(|rest| find(rest, part)) {
        let end = start.checked_add(found)?;
        pieces.push(source.get(start..end)?.as_bytes());
        pieces.push(by);
        start = end.checked_add(part.len())?;
    }
    if pieces.is_empty() {
        return Some(shared(text));
    }
    pieces.push(source.get(start..)?.as_bytes());
    try_from_parts(&pieces)
}

/// Text as it is written in code: in quotes, with `\n`, `\r`, `\t`, `\"`, `\\`, and `\${`
/// escaped, and every other control character as `\u{..}`, and so are the signs that turn text around,
/// which code cannot have as they are (LEX-26).
#[must_use]
pub fn quote(text: &str) -> String {
    format!("\"{}\"", escaped(text))
}

/// A character as it is written in code, in single quotes.
#[must_use]
pub fn quote_character(character: char) -> String {
    match character {
        '"' => "'\"'".to_owned(),
        '\'' => "'\\''".to_owned(),
        other => format!("'{}'", escaped(&other.to_string())),
    }
}

fn turns_text(character: char) -> bool {
    matches!(character, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn escaped(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len());
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '$' if characters.peek() == Some(&'{') => quoted.push_str("\\$"),
            control if control.is_control() || turns_text(control) => {
                write!(quoted, "\\u{{{:x}}}", u32::from(control)).ok();
            }
            other => quoted.push(other),
        }
    }
    quoted
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;

    use super::{
        append_owned, as_str, bytes, character, count_byte, find, join_all, quote, quote_character,
        replace, rfind, string,
    };

    #[test]
    fn joining_texts_that_are_empty_shares_the_one_that_is_not() {
        let (text, empty) = (super::new("ab"), super::new(""));
        let same = join_all([text, empty]);
        assert_eq!(same, text);
        assert_eq!(as_str(same), "ab");
        assert_eq!(objects::count(text), 2);
        let both = join_all([empty, empty]);
        assert_eq!(both, empty);
        assert_eq!(objects::count(empty), 2);
        for object in [same, text, both, empty] {
            objects::release(object);
        }
    }

    #[test]
    fn text_is_quoted_as_it_is_written_in_code() {
        assert_eq!(
            quote("a\"b\\c\n${x}$y\u{1}"),
            "\"a\\\"b\\\\c\\n\\${x}$y\\u{1}\""
        );
        assert_eq!(
            quote("\u{202a}\u{202e}\u{2066}\u{2069}\u{200f}"),
            "\"\\u{202a}\\u{202e}\\u{2066}\\u{2069}\u{200f}\""
        );
        assert_eq!(quote_character('\u{202e}'), "'\\u{202e}'");
        assert_eq!(quote_character('\''), "'\\''");
        assert_eq!(quote_character('"'), "'\"'");
        assert_eq!(quote_character('\t'), "'\\t'");
    }

    #[test]
    fn parts_are_found_and_replaced_from_the_left() {
        assert_eq!(find("banana", "an"), Some(1));
        assert_eq!(find("banana", ""), Some(0));
        assert_eq!(find("banana", "x"), None);
        for count in 0..40 {
            let mut text = "a".repeat(count);
            assert_eq!(find(&text, "a"), (count > 0).then_some(0));
            text.push('b');
            assert_eq!(find(&text, "b"), Some(count));
            assert_eq!(find(&text, "c"), None);
        }
        for count in 0..300 {
            let mut text = "a".repeat(count);
            assert_eq!(rfind(&text, "a"), count.checked_sub(1));
            assert_eq!(rfind(&text, "aa"), count.checked_sub(2));
            assert_eq!(rfind(&text, "ab"), None);
            text.push('b');
            assert_eq!(rfind(&text, "a"), count.checked_sub(1));
            assert_eq!(rfind(&text, "b"), Some(count));
            let missing = format!("{}{}", "b", "a");
            assert_eq!(rfind(&text, &missing), None);
            assert_eq!(rfind(&text, "ab"), count.checked_sub(1));
        }
        assert_eq!(find("banana", ""), Some(0));
        assert_eq!(rfind("banana", ""), Some(6));
        let (text, part, by) = (super::new("aaa"), super::new("aa"), super::new("o"));
        let replaced = replace(text, part, by);
        assert_eq!(string(replaced), "oa");
        assert_eq!(bytes(replaced).len(), 2);
        for object in [text, part, by, replaced] {
            objects::release(object);
        }
    }

    #[test]
    fn a_byte_is_counted_in_pieces_of_eight() {
        for count in 0..40 {
            let mixed = format!("{}x{}", "a".repeat(count), "b".repeat(count));
            assert_eq!(
                count_byte(mixed.as_bytes(), b'a'),
                u64::try_from(count).unwrap_or(0)
            );
            assert_eq!(count_byte(mixed.as_bytes(), b'x'), 1);
            assert_eq!(count_byte(mixed.as_bytes(), b'c'), 0);
            let zeros = format!("{}{}", "\0".repeat(count), "\u{1}".repeat(count));
            assert_eq!(
                count_byte(zeros.as_bytes(), 0),
                u64::try_from(count).unwrap_or(0)
            );
        }
        assert_eq!(count_byte(b"aaaaaaaa", b'a'), 8);
        assert_eq!(count_byte(b"aaaaaaaaa", b'a'), 9);
    }

    // [TYP-92]
    #[test]
    fn a_text_that_only_the_caller_has_grows_in_place() {
        let (start, more) = (super::new("ab"), super::new("é"));
        let first = append_owned(start, more);
        assert_ne!(first, start);
        let second = append_owned(first, more);
        assert_eq!((second, as_str(second)), (first, "abéé"));
        // Somebody else has a reference too, so this is a copy.
        objects::retain(second);
        let third = append_owned(second, more);
        assert_ne!(third, second);
        assert_eq!((as_str(second), as_str(third)), ("abéé", "abééé"));
        for object in [second, third, more] {
            objects::release(object);
        }
    }

    // [TYP-49]
    #[test]
    fn text_is_read_as_its_utf8_bytes() {
        let text = super::new("é😀");
        assert_eq!(bytes(text), "é😀".as_bytes());
        assert_eq!(as_str(text), "é😀");
        assert_eq!(string(text), "é😀");
        assert_eq!(character(0x1f600), '😀');
        assert_eq!(character(0x0011_0000), char::REPLACEMENT_CHARACTER);
        objects::release(text);
    }
}
