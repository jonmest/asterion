//! Short pieces of every length, and longer ones around the borders of the ways to copy, beside memory that nobody
//! may read. Decision 0133 says what else was compared once.

use std::ops::Range;
use std::ptr;
use std::slice;

unsafe extern "C" {
    fn memcpy(to: *mut u8, from: *const u8, count: usize) -> *mut u8;
    fn memmove(to: *mut u8, from: *const u8, count: usize) -> *mut u8;
    fn memset(to: *mut u8, byte: i32, count: usize) -> *mut u8;
    fn memcmp(one: *const u8, other: *const u8, count: usize) -> i32;
    fn bcmp(one: *const u8, other: *const u8, count: usize) -> i32;
}

/// A piece of memory between two pages that nobody may read, so that a byte too many ends the test.
struct Fenced {
    start: *mut u8,
    length: usize,
}

const PAGE: usize = 4096;

impl Fenced {
    fn new(pages: usize) -> Self {
        let whole = (pages + 2) * PAGE;
        let flags = libc::MAP_PRIVATE | libc::MAP_ANONYMOUS;
        // SAFETY: this maps new memory at an address that the system chooses.
        let start = unsafe { libc::mmap(ptr::null_mut(), whole, libc::PROT_NONE, flags, -1, 0) };
        assert_ne!(start, libc::MAP_FAILED);
        let start = start.cast::<u8>().wrapping_add(PAGE);
        let length = pages * PAGE;
        let access = libc::PROT_READ | libc::PROT_WRITE;
        // SAFETY: these pages were mapped above, and nobody uses them yet.
        let changed = unsafe { libc::mprotect(start.cast(), length, access) };
        assert_eq!(changed, 0);
        Self { start, length }
    }

    fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: these are the pages between the two others, which only this value has.
        unsafe { slice::from_raw_parts_mut(self.start, self.length) }
    }

    fn at(&self, place: usize) -> *mut u8 {
        self.start.wrapping_add(place)
    }

    /// Where a piece with `count` bytes begins that is `gap` bytes from the start, or from the end.
    fn places(&self, count: usize, gap: usize) -> [usize; 2] {
        [gap, self.length - count - gap]
    }

    /// The bytes of a piece and some beside it.
    fn around(&self, piece: &Range<usize>) -> Range<usize> {
        piece.start.saturating_sub(48)..(piece.end + 48).min(self.length)
    }
}

/// Bytes that repeat late, so that a piece from a wrong place is another one.
fn pattern(place: usize) -> u8 {
    u8::try_from((place * 7 + place / 251) % 253).unwrap()
}

/// All short lengths, and those around the borders of the ways to copy.
fn lengths() -> impl Iterator<Item = usize> {
    let borders = [97, 127, 128, 129, 300, 1023, 1024, 1025, 1056, 3000];
    (0..=70).chain(borders)
}

/// Each of the lengths with each of some values.
fn with_each<T: Copy>(
    lengths: impl Iterator<Item = usize>,
    values: &[T],
) -> impl Iterator<Item = (usize, T)> {
    lengths.flat_map(move |length| values.iter().map(move |value| (length, *value)))
}

fn copied(source: &Fenced, target: &mut Fenced, from: usize, piece: Range<usize>) {
    let around = target.around(&piece);
    target.bytes()[around.clone()].fill(255);
    let start = target.at(piece.start);
    // SAFETY: both places have as many bytes as the piece, and lie in two different mappings.
    let given = unsafe { memcpy(start, source.at(from), piece.len()) };
    assert_eq!(given, start);
    for place in around {
        let is_inside = piece.contains(&place);
        let wanted = is_inside.then(|| pattern(place - piece.start + from));
        assert_eq!(
            target.bytes()[place],
            wanted.unwrap_or(255),
            "{from} {piece:?} {place}"
        );
    }
}

#[test]
fn a_piece_is_copied_whole_and_nothing_beside_it_changes() {
    let (mut source, mut target) = (Fenced::new(1), Fenced::new(1));
    for (place, byte) in source.bytes().iter_mut().enumerate() {
        *byte = pattern(place);
    }
    let gaps = [(0, 0), (1, 0), (3, 15)];
    for (count, (from_gap, to_gap)) in with_each(lengths(), &gaps) {
        let [first, last] = target.places(count, to_gap);
        for from in source.places(count, from_gap) {
            copied(&source, &mut target, from, first..first + count);
            copied(&source, &mut target, from, last..last + count);
        }
    }
}

fn moved(memory: &mut Fenced, from: usize, piece: Range<usize>) {
    let around = 0..memory.around(&(0..piece.end.max(from + piece.len()))).end;
    for place in around.clone() {
        memory.bytes()[place] = pattern(place);
    }
    // SAFETY: both places have as many bytes as the piece in the same mapping.
    unsafe { memmove(memory.at(piece.start), memory.at(from), piece.len()) };
    for place in around {
        let is_inside = piece.contains(&place);
        let source = is_inside.then(|| place - piece.start + from);
        let wanted = pattern(source.unwrap_or(place));
        assert_eq!(memory.bytes()[place], wanted, "{from} {piece:?} {place}");
    }
}

#[test]
fn a_piece_is_moved_over_itself_in_both_directions() {
    let mut memory = Fenced::new(1);
    let distances = [
        0, 1, 3, 7, 8, 9, 15, 16, 17, 31, 32, 33, 48, 63, 64, 65, 500,
    ];
    for (count, distance) in with_each(lengths(), &distances) {
        moved(&mut memory, 0, distance..distance + count);
        moved(&mut memory, distance, 0..count);
    }
}

fn filled(memory: &mut Fenced, piece: &Range<usize>, byte: i32, wanted: u8) {
    let around = memory.around(piece);
    memory.bytes()[around.clone()].fill(85);
    let start = memory.at(piece.start);
    // SAFETY: the place has as many bytes as the piece.
    let given = unsafe { memset(start, byte, piece.len()) };
    assert_eq!(given, start);
    for place in around {
        let wanted = if piece.contains(&place) { wanted } else { 85 };
        assert_eq!(memory.bytes()[place], wanted, "{piece:?} {place}");
    }
}

#[test]
fn a_piece_is_filled_and_nothing_beside_it_changes() {
    let mut memory = Fenced::new(1);
    for (count, gap) in with_each(lengths(), &[0, 1, 7, 31]) {
        for to in memory.places(count, gap) {
            // Only the lowest byte of the number counts.
            for (byte, wanted) in [(0, 0), (7, 7), (-1, 255), (300, 44)] {
                filled(&mut memory, &(to..to + count), byte, wanted);
            }
        }
    }
}

/// Two pieces that are the same until one byte of the second is changed.
struct Same {
    one: Fenced,
    other: Fenced,
    at: usize,
    other_at: usize,
    count: usize,
}

impl Same {
    fn new(count: usize, gap: usize, other_gap: usize) -> Self {
        let (mut one, mut other) = (Fenced::new(1), Fenced::new(1));
        let ([_, at], [other_at, _]) = (one.places(count, gap), other.places(count, other_gap));
        for place in 0..count {
            one.bytes()[at + place] = pattern(place);
            other.bytes()[other_at + place] = pattern(place);
        }
        Self {
            one,
            other,
            at,
            other_at,
            count,
        }
    }

    /// What the two functions say, the second one whether there is a difference.
    fn compared(&self) -> (i32, bool) {
        let (one, other) = (self.one.at(self.at), self.other.at(self.other_at));
        // SAFETY: both places have `count` bytes.
        let order = unsafe { memcmp(one, other, self.count) };
        // SAFETY: the same.
        let differs = unsafe { bcmp(one, other, self.count) } != 0;
        (order.signum(), differs)
    }

    /// Changes the byte at a place, and the last one, which does not count then.
    fn differs_at(&mut self, place: usize, byte: u8) {
        let start = self.other_at;
        let last = self.count - 1;
        let bytes = &mut self.other.bytes()[start..start + self.count];
        bytes[last] = !bytes[last];
        bytes[place] = byte;
        let order = i32::from(pattern(place)) - i32::from(byte);
        if order != 0 {
            let wanted = (order.signum(), true);
            assert_eq!(self.compared(), wanted, "{} {place} {byte}", self.count);
        }
        let bytes = &mut self.other.bytes()[start..start + self.count];
        bytes[last] = pattern(last);
        bytes[place] = pattern(place);
    }
}

#[test]
fn pieces_have_the_order_of_their_first_difference() {
    for count in lengths() {
        for (gap, other_gap) in [(0, 0), (0, 3), (5, 0)] {
            let mut same = Same::new(count, gap, other_gap);
            assert_eq!(same.compared(), (0, false), "{count}");
            let places = (0..count).filter(|place| *place < 40 || place + 33 > count);
            for (place, byte) in with_each(places, &[0, 127, 128, 255]) {
                same.differs_at(place, byte);
            }
        }
    }
}

/// Lengths for which the processor does all of it with one instruction.
#[test]
fn large_pieces_are_right_too() {
    let (mut source, mut target) = (Fenced::new(140), Fenced::new(140));
    for (place, byte) in source.bytes().iter_mut().enumerate() {
        *byte = pattern(place);
    }
    for count in [16_383, 16_384, 16_385, 262_143, 262_144, 300_001] {
        for gap in [0, 5] {
            let ([from, _], [_, to]) = (source.places(count, gap), target.places(count, gap));
            let piece = to..to + count;
            copied(&source, &mut target, from, piece.clone());
            // SAFETY: both places have `count` bytes.
            let order = unsafe { memcmp(target.at(to), source.at(from), count) };
            assert_eq!(order, 0);
            filled(&mut target, &piece, 9, 9);
        }
    }
}
