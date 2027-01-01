//! The words of static objects: text written in the program, and objects whose fields are known
//! before the program runs. Their count is `STATIC`, so they are never freed.

use asterion_abi::{HEADER_MASKED, Kind, MASKED, MAX_FIELDS, Shape};
use asterion_mir::{Static, StaticField};

use crate::problem::{self, Made};
use crate::symbols::Symbol;

/// A word of a static object.
pub(crate) enum Word {
    /// These bytes.
    Plain([u8; 8]),
    /// The address of this place in the image.
    Address(u64),
    /// The address of this static object plus this offset, in bytes.
    Here(u64),
}

/// The mask of the fields of one group: a bit for each that is an object.
fn mask_of(group: &[StaticField]) -> u64 {
    group.iter().rev().fold(0, |mask, field| {
        mask << 1 | u64::from(matches!(field, StaticField::Static(_)))
    })
}

/// Whether a static object has a word before its header for its full shape.
pub(crate) fn is_wide(object: &Static) -> bool {
    matches!(object, Static::Object { fields, .. } if fields.len() > usize::try_from(MAX_FIELDS).unwrap_or(usize::MAX))
}

/// The bytes before the header of a static object.
pub(crate) fn prefix(object: &Static) -> u64 {
    if is_wide(object) { 8 } else { 0 }
}

/// The words of a static object, where `place` gives the place of a symbol in the image.
pub(crate) fn words(object: &Static, place: impl Fn(Symbol) -> Made<u64>) -> Made<Vec<Word>> {
    match object {
        Static::Text(text) => Ok(text_words(text)),
        Static::Object { kind, tag, fields } => object_words(*kind, *tag, fields, &place),
        Static::Array { kind, elements } => array_words(*kind, elements, &place),
    }
}

fn number(value: u64) -> Word {
    Word::Plain(value.to_le_bytes())
}

fn text_words(text: &str) -> Vec<Word> {
    let shape = Shape {
        kind: Kind::Text,
        tag: 0,
        fields: 0,
    };
    let length = u64::try_from(text.len()).unwrap_or(u64::MAX);
    let mut words = vec![
        number(asterion_abi::header_word(shape, 0)),
        number(shape.legacy_word()),
        number(length),
    ];
    for chunk in text.as_bytes().chunks(8) {
        let mut bytes = [0; 8];
        for (byte, from) in bytes.iter_mut().zip(chunk) {
            *byte = *from;
        }
        words.push(Word::Plain(bytes));
    }
    words
}

fn object_words(
    kind: Kind,
    tag: u16,
    fields: &[StaticField],
    place: impl Fn(Symbol) -> Made<u64>,
) -> Made<Vec<Word>> {
    let count = u32::try_from(fields.len()).map_err(problem::too_large)?;
    let wide = count > MAX_FIELDS;
    let shape = Shape {
        kind,
        tag,
        fields: count,
    };
    let start = usize::try_from(HEADER_MASKED).unwrap_or(4);
    let header_fields = start.min(fields.len());
    let header_mask = fields.get(..header_fields).map_or(0, mask_of);
    let header_mask = u32::try_from(header_mask & 0xf).unwrap_or(0);
    let mut words = Vec::new();
    if wide {
        words.push(number(shape.legacy_word()));
    }
    words.push(number(if wide {
        asterion_abi::wide_header_word(shape, header_mask)
    } else {
        asterion_abi::header_word(shape, header_mask)
    }));
    for field in fields {
        words.push(field_word(field, &place)?);
    }
    let mask_group = usize::try_from(MASKED).unwrap_or(64);
    if let Some(rest) = fields.get(start..) {
        for group in rest.chunks(mask_group) {
            words.push(number(mask_of(group)));
        }
    }
    Ok(words)
}

/// The words of a static array of this kind and these elements.
fn array_words(
    kind: Kind,
    elements: &[StaticField],
    place: &impl Fn(Symbol) -> Made<u64>,
) -> Made<Vec<Word>> {
    let length = u64::try_from(elements.len()).map_err(problem::too_large)?;
    let shape = Shape {
        kind,
        tag: 0,
        fields: u32::try_from(elements.len()).map_err(problem::too_large)?,
    };
    let start = u64::from(asterion_abi::OWN_ELEMENTS.unsigned_abs());
    let mut words = vec![
        number(kind.code()),
        number(shape.legacy_word()),
        number(length),
        Word::Here(start),
    ];
    for element in elements {
        words.push(field_word(element, place)?);
    }
    Ok(words)
}

/// A field of a static object or element of a static array.
fn field_word(field: &StaticField, place: &impl Fn(Symbol) -> Made<u64>) -> Made<Word> {
    Ok(match field {
        StaticField::Number(value) => Word::Plain(value.to_le_bytes()),
        StaticField::Static(id) => Word::Address(place(Symbol::Static(*id))?),
        StaticField::Code(id) => Word::Address(place(Symbol::Function(*id))?),
    })
}
