//! The types of variables as DWARF describes them. A variable is one word, which for most types is
//! the address of an object, so its type is a pointer to a structure with the fields of the object
//! at their places. It has a name of its own, so that nobody sees the pointer.
//!
//! The scripts that show values (`asterion-cli/src/build/debug/`) read the names from here and the shape of
//! each object from the memory. This is what they rely on:
//! - A record or tuple is a structure with its fields.
//! - A type with variants is a union with one structure for each, in their order.
//! - Text is the structure `String`, and an array one with the field `elements`.
//! - A function is a structure with the field `code`.
//! - A value whose type only the caller knows is a structure of one word, `word`.

use asterion_abi::{FIELDS, LENGTH, NumberType, TEXT_BYTES, WORD};
use asterion_mir::names::{Form, NamedField, NamedType, TypeId};

use super::info::{Info, Place};
use super::looks::Entry;
use crate::problem::{self, Made};

/// What a base type is (`DW_ATE_...`).
mod encoding {
    pub(super) const BOOL: u8 = 2;
    pub(super) const FLOAT: u8 = 4;
    pub(super) const SIGNED: u8 = 5;
    pub(super) const UNSIGNED: u8 = 7;
    pub(super) const CHARACTER: u8 = 0x10;
}

/// Types that no program names, which the others are made of.
pub(super) struct Basic {
    /// The type of lengths.
    length: Place,
    byte: Place,
    /// The type of the position in an array.
    position: Place,
}

impl Info {
    /// Adds the types that no program names.
    pub(super) fn basic_types(&mut self) -> Made<Basic> {
        Ok(Basic {
            length: self.base("usize", encoding::UNSIGNED, 8)?,
            byte: self.base("byte", encoding::UNSIGNED, 1)?,
            position: self.base("index", encoding::UNSIGNED, 8)?,
        })
    }

    /// Adds the type with this number.
    pub(super) fn add_type(&mut self, id: TypeId, ty: &NamedType, basic: &Basic) -> Made<()> {
        let name = &ty.name;
        let start = match &ty.form {
            Form::Number(number) => {
                let (encoding, size) = number_form(*number);
                self.base(name, encoding, size)?
            }
            Form::Bool => self.base(name, encoding::BOOL, 1)?,
            Form::Char => self.base(name, encoding::CHARACTER, 4)?,
            Form::Unit => self.empty(name, 8)?,
            Form::Unknown => {
                let start = self.open(Entry::Structure, name, 8)?;
                self.member("word", basic.length, 0)?;
                self.close();
                start
            }
            Form::Wrapper(inner) => self.named(name, *inner)?,
            Form::Text => self.sequence(name, "bytes", basic, |info| {
                info.array_of(basic.byte, basic.position)
            })?,
            Form::Array(element) => self.sequence(name, "elements", basic, |info| {
                info.pointer_to_type(*element)
            })?,
            Form::Record(fields) => {
                let start = self.fields(Entry::Structure, name, fields)?;
                self.object(name, start)?
            }
            Form::Variants(variants) => {
                let mut starts = Vec::new();
                for variant in variants {
                    // lldb takes structures with the same name for the same one.
                    let name = format!("{name}.{}", variant.name);
                    starts.push(self.fields(Entry::Structure, &name, &variant.fields)?);
                }
                let most = variants.iter().map(|variant| variant.fields.len()).max();
                let start = self.open(Entry::Union, name, size(most.unwrap_or_default())?)?;
                for (variant, start) in variants.iter().zip(starts) {
                    self.member(&variant.name, start, 0)?;
                }
                self.close();
                self.object(name, start)?
            }
            Form::Function => {
                let start = self.open(Entry::Structure, name, size(1)?)?;
                self.member("code", basic.length, place(0)?)?;
                self.close();
                self.object(name, start)?
            }
        };
        self.place_type(id, start)
    }

    /// The structure of a record or a variant.
    fn fields(&mut self, entry: Entry, name: &str, fields: &[NamedField]) -> Made<Place> {
        let start = self.open(entry, name, size(fields.len())?)?;
        for (position, field) in fields.iter().enumerate() {
            self.member_of_type(&field.name, field.ty, place(position)?)?;
        }
        self.close();
        Ok(start)
    }

    /// Text or an array: a length, and then what it holds, or the address of that.
    fn sequence(
        &mut self,
        name: &str,
        content: &str,
        basic: &Basic,
        elements: impl FnOnce(&mut Self) -> Made<Place>,
    ) -> Made<Place> {
        let elements = elements(self)?;
        let start = self.open(Entry::Structure, name, size(0)?)?;
        self.member("length", basic.length, offset(LENGTH)?)?;
        self.member(content, elements, offset(TEXT_BYTES)?)?;
        self.close();
        self.object(name, start)
    }

    /// The type of the address of an object whose structure starts at a place, under a name.
    fn object(&mut self, name: &str, start: Place) -> Made<Place> {
        let pointer = self.pointer(start)?;
        self.name_of(name, pointer)
    }
}

/// How the bits of a number are read, and how many bytes of its word it has.
fn number_form(number: NumberType) -> (u8, u8) {
    match number {
        // All of the word, because one byte would be shown as a character.
        NumberType::I8 | NumberType::I16 | NumberType::I32 | NumberType::I64 => {
            (encoding::SIGNED, 8)
        }
        NumberType::U8
        | NumberType::U16
        | NumberType::U32
        | NumberType::U64
        | NumberType::Usize => (encoding::UNSIGNED, 8),
        NumberType::F32 => (encoding::FLOAT, 4),
        NumberType::F64 => (encoding::FLOAT, 8),
    }
}

/// Where a field is in its object.
fn place(position: usize) -> Made<u64> {
    let position = u64::try_from(position).map_err(problem::too_large)?;
    Ok(offset(FIELDS)? + position * offset(WORD)?)
}

/// The size of an object with this many fields.
fn size(fields: usize) -> Made<u64> {
    place(fields)
}

fn offset(offset: i32) -> Made<u64> {
    u64::try_from(offset).map_err(problem::too_large)
}
