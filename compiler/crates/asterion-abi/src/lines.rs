//! The table of the lines of a compiled program: for all of its code, which function, file, and line
//! it is in. A panic finds the places of its calls there (MODE-42), and so do the list of the tasks
//! and the profiles (PRG-55 to PRG-57).
//!
//! The table is part of the data of the image ([`Header::lines`](crate::Header)), and nothing reads
//! it before somebody asks for a place. All its numbers are little-endian words of 4 bytes:
//!
//! 1. How many lines, places, and names it has. A line is a part of the code with one place.
//! 2. For each line where it starts, from the start of the image, in rising order. It ends where the
//!    next one starts. The last line starts at the end of the code, and its place has no names.
//! 3. For each line, in the same order, the position of its place.
//! 4. For each place four words:
//!    - the position of the name of its function;
//!    - the position of the name of its file. The name is empty for code that is in no file of the
//!      program: that of the standard library, and that which makes an object, whose function is
//!      `new` and the type. Only a program that makes profiles has the names of such functions; in
//!      any other one, they are empty as well;
//!    - its line in the file. The highest bit is set if a panic does not list the place, because the
//!      code there neither calls anything of the program nor can panic. Zero if it is not known;
//!    - zero, or one more than the position of the place that it is inside of: the call that the
//!      compiler copied the function into, or the code around that which makes an object.
//! 5. For each name where it ends in the text, and then the text with all names, in UTF-8.
//!
//! Code without a place of its own, such as that which lets go of a value, has the place of the code
//! before it. The place of a call is that of the code just before the address that the called
//! function comes back to.
//!
//! Reading the table takes no memory, so a signal handler may do it.

use std::collections::BTreeMap;

/// The size of a number in the table.
const WORD: usize = 4;

/// How many numbers come before the first line.
const COUNTS: usize = 3;

/// How many numbers a place has.
const PLACE: usize = 4;

/// The bit in the line of a place that a panic does not list.
const UNLISTED: u32 = 1 << 31;

/// The place of some code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place<'table> {
    /// The function that it is in, as the program names it.
    pub function: &'table str,
    /// The path of the file in its package, or nothing if it is in no file of the program.
    pub file: &'table str,
    /// The line in the file, below 2^31.
    pub line: u32,
    /// Whether a panic lists it.
    pub is_listed: bool,
    /// The position of the place that it is inside of, if there is one.
    pub inside: Option<u32>,
}

/// A part of the code with one place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    /// Where it starts, from the start of the image.
    pub start: u32,
    /// The position of its place.
    pub place: u32,
}

/// Writes the table of `lines`, which are in the order of their addresses, with their `places`.
/// `None` if there is too much of something.
#[must_use]
pub fn write_lines(lines: &[Line], places: &[Place<'_>]) -> Option<Vec<u8>> {
    let mut names = Names::default();
    let mut written = Vec::new();
    for place in places {
        let inside = place
            .inside
            .map_or(Some(0), |inside| inside.checked_add(1))?;
        let (function, file) = (names.add(place.function)?, names.add(place.file)?);
        let unlisted = if place.is_listed { 0 } else { UNLISTED };
        written.extend([function, file, place.line | unlisted, inside]);
    }
    let counts = [lines.len(), places.len(), names.ends.len()];
    let mut words = Vec::new();
    for count in counts {
        words.push(u32::try_from(count).ok()?);
    }
    words.extend(lines.iter().map(|line| line.start));
    words.extend(lines.iter().map(|line| line.place));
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

/// A table of lines that is read.
#[derive(Debug, Clone, Copy)]
pub struct Lines<'table> {
    bytes: &'table [u8],
    /// How many lines there are.
    count: usize,
    /// How many places there are.
    places: usize,
    /// How many names there are.
    names: usize,
}

impl<'table> Lines<'table> {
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

    /// The position of the place of the code just before an address, such as that of the call that
    /// comes back to it. `None` outside of the code.
    #[must_use]
    pub fn before(&self, address: u32) -> Option<u32> {
        let position = self.first_from(address)?.checked_sub(1)?;
        if position + 1 >= self.count {
            return None;
        }
        word(self.bytes, COUNTS + self.count + position)
    }

    /// The first place that `is_wanted`, of the one at a position and those that it is inside of,
    /// from the inside out.
    #[must_use]
    pub fn outward(
        &self,
        mut position: Option<u32>,
        is_wanted: impl Fn(&Place<'_>) -> bool,
    ) -> Option<u32> {
        while let Some(place) = self.place(position?) {
            if is_wanted(&place) {
                return position;
            }
            position = place.inside;
        }
        None
    }

    /// The position of the first line that does not start below `address`.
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
    pub fn place(&self, position: u32) -> Option<Place<'table>> {
        let position = usize::try_from(position).ok()?;
        if position >= self.places {
            return None;
        }
        let start = COUNTS + 2 * self.count + position * PLACE;
        let line = word(self.bytes, start + 2)?;
        Some(Place {
            function: self.name(word(self.bytes, start)?)?,
            file: self.name(word(self.bytes, start + 1)?)?,
            line: line & !UNLISTED,
            is_listed: line & UNLISTED == 0,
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
    use super::{Line, Lines, Place, write_lines};

    const PLACE: Place<'_> = Place {
        function: "orders.total",
        file: "src/orders.ast",
        line: 7,
        is_listed: true,
        inside: None,
    };

    // [MODE-42]
    #[test]
    fn a_call_is_found_by_the_address_after_it() {
        let places = [
            PLACE,
            Place {
                function: "a function in orders.total",
                line: 8,
                is_listed: false,
                inside: Some(0),
                ..PLACE
            },
            Place {
                function: "",
                file: "",
                line: 0,
                ..PLACE
            },
        ];
        let lines = [(40, 1), (52, 0), (90, 1), (100, 2)];
        let lines = lines.map(|(start, place)| Line { start, place });
        let bytes = write_lines(&lines, &places).unwrap();
        let table = Lines::read(&bytes).unwrap();
        // A call that comes back to where the next line starts is in the line before it.
        for (after, place) in [(41, 1), (52, 1), (53, 0), (90, 0), (91, 1), (100, 1)] {
            assert_eq!(table.before(after), Some(place), "{after}");
        }
        for outside in [0, 40, 101, u32::MAX] {
            assert_eq!(table.before(outside), None, "{outside}");
        }
        for (position, place) in (0..).zip(places) {
            assert_eq!(table.place(position), Some(place));
        }
        assert_eq!(table.place(3), None);
        assert_eq!(table.outward(Some(1), |place| place.is_listed), Some(0));
        assert_eq!(table.outward(Some(1), |place| place.line == 8), Some(1));
        assert_eq!(table.outward(Some(1), |place| place.line == 9), None);
    }

    // [MODE-42]
    #[test]
    fn a_table_without_lines_finds_none() {
        let bytes = write_lines(&[], &[]).unwrap();
        assert_eq!(Lines::read(&bytes).unwrap().before(1), None);
        assert!(Lines::read(&[]).is_none());
    }
}
