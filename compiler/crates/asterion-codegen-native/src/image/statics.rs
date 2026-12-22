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
            let mut mask = 0u64;
            let mut words = Vec::new();
            for (position, field) in fields.iter().enumerate() {
                words.push(match field {
                    StaticField::Number(value) => number(*value),
                    StaticField::Static(id) => {
                        mask |= 1u64
                            .checked_shl(u32::try_from(position).map_err(problem::too_large)?)
                            .unwrap_or(0);
                        Word::Address(place(Symbol::Static(*id))?)
                    }
                    StaticField::Code(id) => Word::Address(place(Symbol::Function(*id))?),
                });
            }
            let mut all = vec![
                number(STATIC.cast_unsigned()),
                number(shape.word()),
                number(mask),
            ];
            all.extend(words);
            Ok(all)
        }
    }
}
