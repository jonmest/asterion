//! Bytes that are written one after the other: numbers in the forms that DWARF has for them.

use crate::problem::{self, Made, Problem};

/// Bytes with an address in the image, of which the section says where the image starts.
#[derive(Debug, Clone, Default)]
pub(super) struct Bytes(pub(super) Vec<u8>);

impl Bytes {
    pub(super) fn byte(&mut self, byte: u8) {
        self.0.push(byte);
    }

    pub(super) fn half(&mut self, number: u16) {
        self.0.extend_from_slice(&number.to_le_bytes());
    }

    pub(super) fn word(&mut self, number: u32) {
        self.0.extend_from_slice(&number.to_le_bytes());
    }

    pub(super) fn long(&mut self, number: u64) {
        self.0.extend_from_slice(&number.to_le_bytes());
    }

    /// Text that ends with a zero. A zero inside of it would end it too early, and is left out.
    pub(super) fn text(&mut self, text: &str) {
        self.0.extend(text.bytes().filter(|byte| *byte != 0));
        self.0.push(0);
    }

    /// A number in as many bytes as it needs (LEB128).
    pub(super) fn number(&mut self, mut number: u64) {
        loop {
            let low = u8::try_from(number & 0x7f).unwrap_or_default();
            number >>= 7;
            if number == 0 {
                self.0.push(low);
                return;
            }
            self.0.push(low | 0x80);
        }
    }

    /// The same for a number that can be below zero.
    pub(super) fn signed(&mut self, mut number: i64) {
        loop {
            let low = u8::try_from(number & 0x7f).unwrap_or_default();
            number >>= 7;
            let is_last = (number == 0 && low & 0x40 == 0) || (number == -1 && low & 0x40 != 0);
            if is_last {
                self.0.push(low);
                return;
            }
            self.0.push(low | 0x80);
        }
    }

    /// Bytes with their length before them.
    pub(super) fn block(&mut self, bytes: &Bytes) -> Made<()> {
        self.number(u64::try_from(bytes.0.len()).map_err(problem::too_large)?);
        self.0.extend_from_slice(&bytes.0);
        Ok(())
    }

    /// The position of the next byte.
    pub(super) fn position(&self) -> Made<u32> {
        u32::try_from(self.0.len()).map_err(problem::too_large)
    }

    /// Room for a number that is known later.
    pub(super) fn room(&mut self) -> Made<u32> {
        let at = self.position()?;
        self.word(0);
        Ok(at)
    }

    /// Fills the room at a position with a number.
    pub(super) fn fill(&mut self, at: u32, number: u32) -> Made<()> {
        let at = usize::try_from(at).map_err(problem::too_large)?;
        let room = self.0.get_mut(at..at + 4);
        let room = room.ok_or(Problem::Broken("a number outside of a section"))?;
        room.copy_from_slice(&number.to_le_bytes());
        Ok(())
    }

    /// Fills the room at a position with how many bytes come after it.
    pub(super) fn fill_length(&mut self, at: u32) -> Made<()> {
        let length = self.position()?.checked_sub(at + 4);
        self.fill(at, length.ok_or(Problem::Broken("a length below zero"))?)
    }
}

#[cfg(test)]
mod tests {
    use super::Bytes;

    // [PRG-76]
    #[test]
    fn numbers_have_the_bytes_that_the_standard_of_dwarf_shows() {
        let mut bytes = Bytes::default();
        for number in [2, 127, 128, 12857] {
            bytes.number(number);
        }
        for number in [2, -2, 127, -127, 128, -128, 129, -129] {
            bytes.signed(number);
        }
        let unsigned = [2, 127, 0x80, 1, 0xb9, 0x64];
        let signed = [
            2, 0x7e, 0xff, 0, 0x81, 0x7f, 0x80, 1, 0x80, 0x7f, 0x81, 1, 0xff, 0x7e,
        ];
        assert_eq!(bytes.0, [&unsigned[..], &signed[..]].concat());
    }
}
