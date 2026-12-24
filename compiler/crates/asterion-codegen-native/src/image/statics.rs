//! The words of static objects: text written in the program, and objects whose fields are known
//! before the program runs. Their count is `STATIC`, so they are never freed.

use asterion_abi::{Kind, STATIC, Shape};
use asterion_mir::{Static, StaticField};

use crate::problem::{self, Made};
use crate::symbols::Symbol;

/// A word of a static object.
pub(crate) enum Word {
    /// These bytes.
    Plain([u8; 8]),
    /// The address of this place in the image.
    Address(u64),
}

/// How many fields a mask stands for (`asterion_abi::MASKED`).
const MASK_BITS: usize = 64;

/// The mask of the fields of one group: a bit for each that is an object.
fn mask_of(group: &[StaticField]) -> u64 {
    group.iter().rev().fold(0, |mask, field| {
        mask << 1 | u64::from(matches!(field, StaticField::Static(_)))
    })
}

/// The words of a static object, where `place` gives the place of a symbol in the image.
pub(crate) fn words(object: &Static, place: impl Fn(Symbol) -> Made<u64>) -> Made<Vec<Word>> {
    let number = |value: u64| Word::Plain(value.to_le_bytes());
    match object {
        Static::Text(text) => {
            let shape = Shape {
                kind: Kind::Text,
                tag: 0,
                fields: 0,
            };
            let length = u64::try_from(text.len()).map_err(problem::too_large)?;
            let mut words = vec![
                number(STATIC.cast_unsigned()),
                number(shape.word()),
                number(length),
            ];
            for chunk in text.as_bytes().chunks(8) {
                let mut bytes = [0; 8];
                for (byte, from) in bytes.iter_mut().zip(chunk) {
                    *byte = *from;
                }
                words.push(Word::Plain(bytes));
            }
            Ok(words)
        }
        Static::Object { kind, tag, fields } => {
            let shape = Shape {
                kind: *kind,
                tag: *tag,
                fields: u32::try_from(fields.len()).map_err(problem::too_large)?,
            };
            let mut masks = fields.chunks(MASK_BITS).map(|group| number(mask_of(group)));
            let mut words = vec![
                number(STATIC.cast_unsigned()),
                number(shape.word()),
                masks.next().unwrap_or_else(|| number(0)),
            ];
            for field in fields {
                words.push(match field {
                    StaticField::Number(value) => number(*value),
                    StaticField::Static(id) => Word::Address(place(Symbol::Static(*id))?),
                    StaticField::Code(id) => Word::Address(place(Symbol::Function(*id))?),
                });
            }
            words.extend(masks);
            Ok(words)
        }
    }
}
