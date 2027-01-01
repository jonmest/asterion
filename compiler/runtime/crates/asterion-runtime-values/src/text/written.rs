//! A text that is written part by part, in the object where it stays.

use asterion_abi::{LENGTH, SHAPE, TEXT_BYTES};
use asterion_runtime_objects::{memory, objects, upward};

use crate::text::base::{self, TOO_LONG};

/// How many bytes come before those of a text: its count, its shape, and its length.
const HEAD: usize = size_of::<[u64; 3]>();

/// The room of the first object. With what is before its bytes, it is a block of 128 bytes.
const FIRST_ROOM: usize = 128 - HEAD;

/// A text that is not whole yet, so nobody else has it. What is added is copied once, and again only when the text needs
/// a larger object, which is each time at least twice as large.
#[derive(Debug)]
pub(crate) struct Written {
    text: u64,
    length: usize,
    room: usize,
}

impl Written {
    /// An empty one.
    pub(crate) fn new() -> Written {
        Written::with_room(FIRST_ROOM)
    }

    /// An empty one with room for this many bytes.
    pub(crate) fn with_room(room: usize) -> Written {
        let Some(text) = u64::try_from(room).ok().and_then(base::try_text) else {
            upward::panic(TOO_LONG)
        };
        Written {
            text,
            length: 0,
            room,
        }
    }

    /// Adds bytes. All of them together have to be UTF-8 at the end.
    #[inline]
    pub(crate) fn add(&mut self, bytes: &[u8]) {
        if bytes.len() > self.room - self.length {
            self.grow(bytes.len());
        }
        base::put(self.text, self.length, bytes);
        self.length += bytes.len();
    }

    /// Moves to a larger object, with room for `more` bytes after those that are there.
    #[cold]
    fn grow(&mut self, more: usize) {
        let doubled = self.room.saturating_add(HEAD).saturating_mul(2) - HEAD;
        let needed = self.length.saturating_add(more);
        // Something comes after a long part as well, if only a sign that ends it.
        let least = needed.saturating_add(needed / 8);
        let mut larger = Written::with_room(least.max(doubled));
        larger.add(self.bytes());
        objects::release(self.text);
        *self = larger;
    }

    fn bytes(&self) -> &[u8] {
        memory::bytes(self.text, TEXT_BYTES, self.length)
    }

    /// The text. It keeps the room that is left for what is added to it later, unless that is more than all the rest.
    pub(crate) fn done(self) -> u64 {
        if (self.length + HEAD) * 2 <= self.room + HEAD {
            let text = base::from_bytes(self.bytes());
            objects::release(self.text);
            return text;
        }
        // A text of 4 GiB does not say what room it has.
        let room = u32::try_from(self.room).unwrap_or(0);
        memory::write(self.text, SHAPE, base::text_shape(room));
        let length = u64::try_from(self.length).unwrap_or(u64::MAX);
        memory::write(self.text, LENGTH, length);
        self.text
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::TEXT_BYTES;
    use asterion_runtime_objects::objects;

    use super::{HEAD, Written};
    use crate::text::{append_owned, as_str, new};

    // [TYP-62]
    #[test]
    fn what_is_added_stays_in_its_order_while_the_text_grows() {
        for count in [0, 1, 39, 40, 41, 103, 104, 105, 1000, 5000] {
            let mut written = Written::new();
            let mut expected = String::new();
            for number in 0..count {
                let part = if number % 7 == 0 { "é" } else { "a" };
                written.add(part.as_bytes());
                expected.push_str(part);
            }
            let text = written.done();
            assert_eq!(as_str(text), expected);
            objects::release(text);
        }
    }

    // [TYP-62]
    #[test]
    fn a_part_that_is_larger_than_twice_the_text_has_room() {
        let mut written = Written::with_room(0);
        written.add(b"a");
        written.add(&[b'b'; 3000]);
        let text = written.done();
        assert_eq!(as_str(text), format!("a{}", "b".repeat(3000)));
        objects::release(text);
    }

    // [TYP-92]
    #[test]
    fn the_room_that_is_left_is_used_and_not_passed() {
        let mut written = Written::new();
        written.add(&[b'a'; 100]);
        let text = written.done();
        let more = new("bcde");
        let same = append_owned(text, more);
        assert_eq!(same, text);
        let other = append_owned(same, more);
        assert_ne!(other, same);
        assert_eq!(as_str(other), format!("{}bcdebcde", "a".repeat(100)));
        assert_eq!(usize::try_from(TEXT_BYTES), Ok(HEAD));
        for object in [other, more] {
            objects::release(object);
        }
    }
}
