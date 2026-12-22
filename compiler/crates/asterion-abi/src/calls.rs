//! The table of the calls of a compiled program, from which a panic finds the function, the file,
//! and the line of each call that has not ended (MODE-42).
//!
//! The table is part of the data of the image, and nothing reads it unless the program panics. All
//! its numbers are little-endian words of 4 bytes:
//!
//! 1. How many calls, places, and names it has.
//! 2. For each call the address after it, from the start of the image, in rising order. This is
//!    the address that the called function returns to.
//! 3. For each call, in the same order, the position of its place.
//! 4. For each place four words: the positions of the names of its function and of its file, its
//!    line, and zero or one more than the position of the place that it was copied into, if the
//!    compiler copied the function into the one that called it.
//! 5. For each name where it ends in the text, and then the text with all names, in UTF-8.
//!
//! Reading it takes no memory, so a signal handler may do it.

use std::collections::BTreeMap;

/// The size of a number in the table.
const WORD: usize = 4;

/// How many numbers come before the first call.
const COUNTS: usize = 3;

/// How many numbers a place has.
const PLACE: usize = 4;

/// The place of a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CallPlace<'table> {
    /// The function that it is in, as the program names it.
    pub function: &'table str,
    /// The path of the file in its package.
    pub file: &'table str,
    /// The line.
    pub line: u32,
    /// The position of the place that the function was copied into, if it was.
    pub inside: Option<u32>,
}

/// A call: the address after it, from the start of the image, and the position of its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Call {
    /// The address after it.
    pub after: u32,
    /// The position of its place.
    pub place: u32,
}

/// Writes the table of `calls`, which are in the order of their addresses, with their `places`.
/// `None` if there is too much of something.
#[must_use]
pub fn write_calls(calls: &[Call], places: &[CallPlace<'_>]) -> Option<Vec<u8>> {
    let mut names = Names::default();
    let mut written = Vec::new();
    for place in places {
        let inside = place
            .inside
            .map_or(Some(0), |inside| inside.checked_add(1))?;
        let (function, file) = (names.add(place.function)?, names.add(place.file)?);
        written.extend([function, file, place.line, inside]);
    }
    let counts = [calls.len(), places.len(), names.ends.len()];
    let mut words = Vec::new();
    for count in counts {
        words.push(u32::try_from(count).ok()?);
    }
    words.extend(calls.iter().map(|call| call.after));
    words.extend(calls.iter().map(|call| call.place));
    words.extend(written);
    words.extend(names.ends);
    let mut bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    bytes.extend(names.text.as_bytes());
    Some(bytes)
}

/// The names in a table while it is written, each once.
#[derive(Default)]
struct Names {
    text: String,
    ends: Vec<u32>,
    known: BTreeMap<String, u32>,
}

impl Names {
    fn add(&mut self, name: &str) -> Option<u32> {
        if let Some(position) = self.known.get(name) {
            return Some(*position);
        }
        let position = u32::try_from(self.ends.len()).ok()?;
        self.text.push_str(name);
        self.ends.push(u32::try_from(self.text.len()).ok()?);
        self.known.insert(name.to_owned(), position);
        Some(position)
    }
}

/// A table of calls that is read.
#[derive(Debug, Clone, Copy)]
pub struct Calls<'table> {
    bytes: &'table [u8],
    /// How many calls there are.
    count: usize,
    /// How many places there are.
    places: usize,
    /// How many names there are.
    names: usize,
}

impl<'table> Calls<'table> {
    /// The table in `bytes`, unless they are too short for one.
    #[must_use]
    pub fn read(bytes: &'table [u8]) -> Option<Self> {
        let count = |position| usize::try_from(word(bytes, position)?).ok();
        Some(Self {
            bytes,
            count: count(0)?,
            places: count(1)?,
            names: count(2)?,
        })
    }

    /// The position of the place of the call that the address `after` comes after.
    #[must_use]
    pub fn find(&self, after: u32) -> Option<u32> {
        let position = self.first_from(after)?;
        let is_found = position < self.count && word(self.bytes, COUNTS + position)? == after;
        is_found.then(|| word(self.bytes, COUNTS + self.count + position))?
    }

    /// In a table of the places where code starts, not of calls ([`Header::lines`](crate::Header)):
    /// the position of the place that the code at `address` belongs to.
    #[must_use]
    pub fn before(&self, address: u32) -> Option<u32> {
        let position = self.first_from(address.checked_add(1)?)?.checked_sub(1)?;
        word(self.bytes, COUNTS + self.count + position)
    }

    /// The position of the first address that is not below `address`.
    fn first_from(&self, address: u32) -> Option<usize> {
        let (mut low, mut high) = (0, self.count);
        while low < high {
            let middle = low.midpoint(high);
            if word(self.bytes, COUNTS + middle)? < address {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        Some(low)
    }

    /// The place at a position.
    #[must_use]
    pub fn place(&self, position: u32) -> Option<CallPlace<'table>> {
        let position = usize::try_from(position).ok()?;
        if position >= self.places {
            return None;
        }
        let start = COUNTS + 2 * self.count + position * PLACE;
        Some(CallPlace {
            function: self.name(word(self.bytes, start)?)?,
            file: self.name(word(self.bytes, start + 1)?)?,
            line: word(self.bytes, start + 2)?,
            inside: word(self.bytes, start + 3)?.checked_sub(1),
        })
    }

    fn name(&self, position: u32) -> Option<&'table str> {
        let position = usize::try_from(position).ok()?;
        let ends = COUNTS + 2 * self.count + self.places * PLACE;
        let end = |position| usize::try_from(word(self.bytes, ends + position)?).ok();
        let start = match position.checked_sub(1) {
            Some(before) => end(before)?,
            None => 0,
        };
        let text = self.bytes.get((ends + self.names) * WORD..)?;
        str::from_utf8(text.get(start..end(position)?)?).ok()
    }
}

/// The number at a position, counted in numbers.
fn word(bytes: &[u8], position: usize) -> Option<u32> {
    let start = position.checked_mul(WORD)?;
    let bytes = bytes.get(start..start.checked_add(WORD)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::{Call, CallPlace, Calls, write_calls};

    // [MODE-42]
    #[test]
    fn a_call_is_found_by_the_address_after_it() {
        let place = |function, line, inside| CallPlace {
            function,
            file: "src/orders.ast",
            line,
            inside,
        };
        let places = [
            place("orders.total", 7, None),
            place("a function in orders.total", 8, Some(0)),
        ];
        let calls = [(40, 1), (52, 0), (90, 1)].map(|(after, place)| Call { after, place });
        let bytes = write_calls(&calls, &places).unwrap();
        let table = Calls::read(&bytes).unwrap();
        for call in calls {
            assert_eq!(table.find(call.after), Some(call.place));
        }
        for other in [0, 41, 89, 91, u32::MAX] {
            assert_eq!(table.find(other), None);
        }
        assert_eq!(table.before(39), None);
        for (address, place) in [(40, 1), (51, 1), (52, 0), (89, 0), (90, 1), (1000, 1)] {
            assert_eq!(table.before(address), Some(place), "{address}");
        }
        assert_eq!(table.place(0), Some(places[0]));
        assert_eq!(table.place(1), Some(places[1]));
        assert_eq!(table.place(2), None);
    }

    // [MODE-42]
    #[test]
    fn a_table_without_calls_finds_none() {
        let bytes = write_calls(&[], &[]).unwrap();
        assert_eq!(Calls::read(&bytes).unwrap().find(0), None);
        assert!(Calls::read(&[]).is_none());
    }
}
