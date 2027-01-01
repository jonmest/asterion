//! The ways in which two values are compared, and which one a closure stands for.

use std::cmp::Ordering;
use std::mem;

use asterion_abi::{FIELDS, GREATER, LAST_ORDER_TAG, ORD_COMPARE, ORD_HASH, ORDER_ITSELF, Order};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{entries, memory, objects};

use crate::maps::hashes;
use crate::orders::sorting;
use crate::orders::{bytes, described, merge};
use crate::text;

/// The function of a closure without effects, with the closure, its handlers, and two arguments.
type Compare = extern "C" fn(u64, u64, u64, u64) -> Pair;

/// The same for a function of an implementation of `Ord`, with the evidence before the two arguments.
type Member = extern "C" fn(u64, u64, u64, u64, u64) -> Pair;

/// The way in which values are sorted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// From the smallest to the largest.
    Ascending,
    /// From the largest to the smallest.
    Descending,
}

/// The bit that says that a number is negative.
const SIGN: u64 = 1 << 63;

/// A key and its value, or another word that goes with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Keyed {
    pub(crate) key: u64,
    pub(crate) value: u64,
}

/// How two values are compared.
pub(crate) trait Compares {
    /// Whether a map keeps the hashes of its keys, because only code of the program makes them.
    const KEEPS_HASHES: bool = false;

    /// The order of two values.
    fn order(&mut self, left: u64, right: u64) -> Ordering;

    /// The hash of a value, which is the same for equal ones, or 0 if it has none (`hashes`).
    fn hash(&mut self, value: u64) -> u64;

    /// Whether two values are equal.
    fn is_same(&mut self, left: u64, right: u64) -> bool {
        self.order(left, right) == Ordering::Equal
    }

    /// Sorts keys, of which no two are equal, with what goes with them.
    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        keys.sort_unstable_by(|left, right| self.order(left.key, right.key));
    }

    /// Sorts words from the smallest to the largest, or the other way round, if `direction` says
    /// so. Equal ones keep their order.
    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        sorting::sort_default(self, words, direction);
    }

    /// Sorts the places of `keys` into `places`, which is filled in from 0 on. Equal keys keep the
    /// order of their places.
    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        sorting::places_default(self, keys, places, direction);
    }

    /// The stop signal of the function if it panicked inside `catch_panic` or a request. The orders after
    /// that mean nothing.
    fn stopped(&self) -> Option<Pair> {
        None
    }
}

/// Numbers whose words are compared as signed ones.
pub(super) struct Signed;

/// Numbers whose words are compared as they are, characters, and `Bool`.
pub(super) struct Unsigned;

/// `f64`, in the order in which `NaN` is the largest and both zeros are equal (TYP-47).
pub(super) struct Double;

/// `f32`, whose order and hash are those of the same number as `f64`.
pub(super) struct Single;

/// Texts, by their bytes, which is the order of their characters (TYP-49).
pub(super) struct Texts;

/// The code of a function of the program, with or without evidence.
#[derive(Clone, Copy)]
enum CalledCode {
    /// A closure of its own.
    Closure(Compare),
    /// A function of an implementation, which gets the evidence before the values.
    Member(Member),
}

/// A function of the program.
struct Called {
    function: u64,
    /// The evidence for `Ord` that has the function, or 0 if it is a closure of its own.
    evidence: u64,
    /// The position of the variant `Greater`. `Equal` is the one before it.
    greater: u64,
    /// As `entries::keeping` has it, which would read the note again for each pair.
    own: entries::Noted,
    stopped: Option<Pair>,
    /// The address of the code, read once, as every comparison uses it.
    code: CalledCode,
}

impl Called {
    fn new(function: u64, evidence: u64, greater: u64) -> Self {
        let code = memory::read(function, FIELDS);
        let code = if evidence == 0 {
            CalledCode::Closure(closure_code(code))
        } else {
            CalledCode::Member(member_code(code))
        };
        Self {
            function,
            evidence,
            greater,
            own: entries::noted(),
            stopped: None,
            code,
        }
    }

    /// Calls it. A function without effects gets zero for its handlers.
    fn call(&self, left: u64, right: u64) -> Pair {
        match self.code {
            CalledCode::Closure(code) => code(self.function, 0, left, right),
            CalledCode::Member(code) => code(self.function, 0, self.evidence, left, right),
        }
    }
}

impl Compares for Signed {
    fn hash(&mut self, value: u64) -> u64 {
        hashes::word(value)
    }

    fn is_same(&mut self, left: u64, right: u64) -> bool {
        left == right
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        left.cast_signed().cmp(&right.cast_signed())
    }

    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        bytes::sort_near(keys, |word| word ^ SIGN, |number| number ^ SIGN);
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        bytes::stable(words, &|word| word ^ SIGN, direction);
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        bytes::sort_places(keys, places, &|word| word ^ SIGN, direction);
    }
}

impl Compares for Unsigned {
    fn hash(&mut self, value: u64) -> u64 {
        hashes::word(value)
    }

    fn is_same(&mut self, left: u64, right: u64) -> bool {
        left == right
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        left.cmp(&right)
    }

    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        bytes::sort_near(keys, |word| word, |number| number);
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        bytes::stable(words, &|word| word, direction);
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        bytes::sort_places(keys, places, &|word| word, direction);
    }
}

impl Compares for Double {
    fn hash(&mut self, value: u64) -> u64 {
        hashes::double(value)
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        let (left, right) = (f64::from_bits(left), f64::from_bits(right));
        left.partial_cmp(&right)
            .unwrap_or_else(|| left.is_nan().cmp(&right.is_nan()))
    }

    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        bytes::sort(keys, sorting::double_key);
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        bytes::stable(words, &sorting::double_key, direction);
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        bytes::sort_places(keys, places, &sorting::double_key, direction);
    }
}

impl Compares for Single {
    fn hash(&mut self, value: u64) -> u64 {
        Double.hash(as_double(value))
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        Double.order(as_double(left), as_double(right))
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        bytes::stable(
            words,
            &|word| sorting::double_key(as_double(word)),
            direction,
        );
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        bytes::sort_places(
            keys,
            places,
            &|word| sorting::double_key(as_double(word)),
            direction,
        );
    }
}

/// The word of an `f64` that is the number of an `f32` in a word.
fn as_double(word: u64) -> u64 {
    let [one, two, three, four, ..] = word.to_le_bytes();
    f64::from(f32::from_le_bytes([one, two, three, four])).to_bits()
}

impl Compares for Texts {
    fn hash(&mut self, value: u64) -> u64 {
        hashes::text(text::bytes(value))
    }

    fn is_same(&mut self, left: u64, right: u64) -> bool {
        left == right || text::bytes(left) == text::bytes(right)
    }

    // Eight bytes mostly decide, and are at hand. Keys often begin alike, as `user:1` and `user:2` do, so
    // they are the first ones after what all have in common.
    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        let Some(first) = keys.first().map(|first| text::bytes(first.key)) else {
            return;
        };
        let common = keys.iter().fold(first.len(), |common, key| {
            let pairs = first.iter().zip(text::bytes(key.key)).take(common);
            pairs.take_while(|(one, other)| one == other).count()
        });
        let mut all: Vec<(u64, Keyed)> = keys
            .iter()
            .map(|key| {
                let rest = text::bytes(key.key).get(common..).unwrap_or_default();
                (beginning(rest), *key)
            })
            .collect();
        all.sort_unstable_by(|(one, left), (other, right)| {
            let order = one.cmp(other);
            order.then_with(|| text::bytes(left.key).cmp(text::bytes(right.key)))
        });
        for (slot, (_, key)) in keys.iter_mut().zip(all) {
            *slot = key;
        }
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        text::bytes(left).cmp(text::bytes(right))
    }

    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        if words.len() < PREFIX_FEW {
            return sorting::sort_default(self, words, direction);
        }
        let places = sorted_text_places(words, direction);
        let mut sorted = Vec::with_capacity(places.len());
        for place in places {
            let word = usize::try_from(place)
                .ok()
                .and_then(|at| words.get(at))
                .copied()
                .unwrap_or(0);
            sorted.push(word);
        }
        words.copy_from_slice(&sorted);
    }

    fn places(&mut self, keys: &[u64], places: &mut [u64], direction: Direction) {
        if places.len() < PREFIX_FEW || keys.len() != places.len() {
            return sorting::places_default(self, keys, places, direction);
        }
        for (slot, place) in places.iter_mut().zip(sorted_text_places(keys, direction)) {
            *slot = place;
        }
    }
}

/// Fewer texts than this are sorted as they are, without a prefix key for each.
const PREFIX_FEW: usize = 32;

/// The places of texts in the order of their bytes, and with equal texts the order of their places.
fn sorted_text_places(words: &[u64], direction: Direction) -> Vec<u64> {
    let common = common_start(words);
    let mut all: Vec<(u64, u64)> = words
        .iter()
        .enumerate()
        .map(|(at, word)| {
            let rest = text::bytes(*word).get(common..).unwrap_or_default();
            (beginning(rest), u64::try_from(at).unwrap_or(0))
        })
        .collect();
    all.sort_unstable_by(|(one_prefix, one_place), (other_prefix, other_place)| {
        let one = text_at(words, *one_place);
        let other = text_at(words, *other_place);
        let order = match direction {
            Direction::Ascending => one_prefix.cmp(other_prefix).then_with(|| one.cmp(other)),
            Direction::Descending => other_prefix.cmp(one_prefix).then_with(|| other.cmp(one)),
        };
        order.then_with(|| one_place.cmp(other_place))
    });
    all.iter().map(|(_, place)| *place).collect()
}

/// How many bytes all these texts begin with.
fn common_start(words: &[u64]) -> usize {
    let Some(first) = words.first().map(|word| text::bytes(*word)) else {
        return 0;
    };
    words.iter().fold(first.len(), |common, word| {
        let pairs = first.iter().zip(text::bytes(*word)).take(common);
        pairs.take_while(|(one, other)| one == other).count()
    })
}

/// The bytes of the text at a place, or none if the place is not one.
fn text_at(words: &[u64], place: u64) -> &[u8] {
    usize::try_from(place)
        .ok()
        .and_then(|at| words.get(at))
        .map_or(&[], |word| text::bytes(*word))
}

impl Compares for Called {
    const KEEPS_HASHES: bool = true;

    fn hash(&mut self, value: u64) -> u64 {
        // A closure that only compares is never asked.
        if self.evidence == 0 || self.stopped.is_some() {
            return 0;
        }
        let function = objects::field(self.evidence, ORD_HASH);
        let code = closure_code(memory::read(function, FIELDS));
        let ended = code(function, 0, self.evidence, value);
        entries::note(self.own);
        if ended.status != 0 {
            self.stopped = Some(ended);
            return 0;
        }
        ended.value
    }

    // The sort of Rust stops the program if a function gives orders that do not fit together.
    fn sort_keys(&mut self, keys: &mut [Keyed]) {
        merge::sort(keys, &mut |left: Keyed, right: Keyed| {
            self.order(left.key, right.key) == Ordering::Greater
        });
    }

    fn order(&mut self, left: u64, right: u64) -> Ordering {
        if self.stopped.is_some() {
            return Ordering::Equal;
        }
        let ended = self.call(left, right);
        entries::note(self.own);
        if ended.status != 0 {
            self.stopped = Some(ended);
            return Ordering::Equal;
        }
        let order = ended.value;
        let tag = u64::from(objects::tag_of(order));
        if objects::count(order) != 0 {
            objects::release(order);
        }
        tag.saturating_add(1).cmp(&self.greater)
    }

    // The sort of Rust stops the program if a function gives orders that do not fit together.
    fn sort(&mut self, words: &mut [u64], direction: Direction) {
        merge::sort(words, &mut |left, right| match direction {
            Direction::Ascending => self.order(left, right) == Ordering::Greater,
            Direction::Descending => self.order(left, right) == Ordering::Less,
        });
    }

    fn stopped(&self) -> Option<Pair> {
        self.stopped
    }
}

/// Something that is done with the order of a function.
pub(crate) trait WithOrder {
    /// The result.
    type Result;

    /// Does it.
    fn with(self, order: &mut impl Compares) -> Self::Result;
}

/// Does something with the order that `compare` gives. Bits 0 to 15 of `how` are the position of the variant
/// `Greater` of `Ordering`. If the bits above are 0, `compare` is a closure. If they are `ORDER_ITSELF`, it
/// describes the order. Otherwise it is evidence for `Ord`, with the closure of its function `compare` at this
/// position, counted from 1.
pub(crate) fn with_order<W: WithOrder>(compare: u64, how: u64, does: W) -> W::Result {
    if how >> 16 == ORDER_ITSELF {
        return with_keys(compare, does);
    }
    if how >> 16 != 0
        && let Some(order) = described::order_in(compare)
    {
        return with_keys(order, does);
    }
    let position = u32::try_from(how >> 16).unwrap_or(0);
    let (function, evidence) = match position.checked_sub(1) {
        Some(position) => (objects::field(compare, position), compare),
        None => (compare, 0),
    };
    match Order::from_tag(u64::from(objects::tag_of(function))) {
        Order::Signed => does.with(&mut Signed),
        Order::Unsigned => does.with(&mut Unsigned),
        Order::Double => does.with(&mut Double),
        Order::Single => does.with(&mut Single),
        Order::Text => does.with(&mut Texts),
        Order::Called => does.with(&mut Called::new(function, evidence, how & 0xffff)),
    }
}

/// The first eight bytes of a text as a number, which is not greater for a text that comes before.
fn beginning(bytes: &[u8]) -> u64 {
    let mut first = [0; 8];
    for (slot, byte) in first.iter_mut().zip(bytes) {
        *slot = *byte;
    }
    u64::from_be_bytes(first)
}

/// The order of the keys of a map as it keeps it: the tag of an [`Order`] or an object that describes it if the
/// runtime library compares them itself, or else the evidence for `Ord`. It gets one of these, or evidence that
/// has the order.
pub(crate) fn order_of_keys(order: u64) -> u64 {
    if order <= LAST_ORDER_TAG {
        return order;
    }
    described::order_in(order).unwrap_or(order)
}

/// Whether only code of the program can compare keys with this order, as `order_of_keys` gives it.
pub(crate) fn is_called(order: u64) -> bool {
    order > LAST_ORDER_TAG && described::described(order).is_none()
}

/// Does something with the order of the keys of a map, which is as `order_of_keys` gives it.
#[inline]
pub(crate) fn with_keys<W: WithOrder>(order: u64, does: W) -> W::Result {
    if order > LAST_ORDER_TAG
        && let Some(mut described) = described::described(order)
    {
        return does.with(&mut described);
    }
    match Order::from_tag(order) {
        Order::Signed => does.with(&mut Signed),
        Order::Unsigned => does.with(&mut Unsigned),
        Order::Double => does.with(&mut Double),
        Order::Single => does.with(&mut Single),
        Order::Text => does.with(&mut Texts),
        Order::Called => does.with(&mut Called::new(
            objects::field(order, ORD_COMPARE),
            order,
            GREATER,
        )),
    }
}

/// The function at the address of the code of a closure.
fn closure_code(code: u64) -> Compare {
    let pointer = memory::pointer::<u8>(code).cast_const();
    // SAFETY: compiled code put the address of a function into the closure, which takes the closure,
    // its handlers, and two values, and gives back a value and a stop signal, in the C calling
    // convention (`SystemV`).
    unsafe { mem::transmute::<*const u8, Compare>(pointer) }
}

/// The same for a function of an implementation, which gets the evidence for it before the values.
fn member_code(code: u64) -> Member {
    let pointer = memory::pointer::<u8>(code).cast_const();
    // SAFETY: as for `closure_code`, with one word more.
    unsafe { mem::transmute::<*const u8, Member>(pointer) }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{Compares, Double, Signed};

    // [TYP-49], [TYP-60]
    #[test]
    fn text_sorts_and_places_use_prefixes_and_keep_equal_texts_in_order() {
        let ids = text_samples();
        for count in [0usize, 1, 2, 5, 31, 32, 33, ids.len()] {
            text_sorts_and_places(&ids[..count]);
        }
        for id in ids {
            asterion_runtime_objects::objects::release(id);
        }
    }

    /// Texts that share long starts, short ones, NUL bytes, multibyte letters, and repeats.
    fn text_samples() -> Vec<u64> {
        use crate::text;
        let mut samples: Vec<String> = vec![
            String::new(),
            "a".into(),
            "a\0".into(),
            "a\0b".into(),
            "a longer prefix one".into(),
            "a longer prefix two".into(),
            "1234567".into(),
            "12345678".into(),
            "123456789".into(),
            "é".into(),
            "\u{10ffff}".into(),
        ];
        samples.extend((0..70).map(|at| format!("user:{at:03}")));
        samples.extend((0..8).map(|at| format!("user:{at:03}")));
        samples.iter().map(|text| text::new(text)).collect()
    }

    fn text_sorts_and_places(original: &[u64]) {
        use crate::orders::Direction;
        use crate::orders::compares::Texts;
        use crate::text;
        let bytes: Vec<Vec<u8>> = original
            .iter()
            .map(|word| text::bytes(*word).to_vec())
            .collect();
        for direction in [Direction::Ascending, Direction::Descending] {
            let descending = direction == Direction::Descending;
            let mut expected: Vec<usize> = (0..original.len()).collect();
            expected.sort_by(|left, right| {
                let one = bytes.get(*left).map(Vec::as_slice).unwrap_or(&[]);
                let other = bytes.get(*right).map(Vec::as_slice).unwrap_or(&[]);
                let order = if descending {
                    other.cmp(one)
                } else {
                    one.cmp(other)
                };
                order.then_with(|| left.cmp(right))
            });
            let mut words = original.to_vec();
            let mut order = Texts;
            order.sort(&mut words, direction);
            let expected_words: Vec<u64> = expected
                .iter()
                .filter_map(|at| original.get(*at).copied())
                .collect();
            assert_eq!(words, expected_words);
            let mut places = vec![0u64; original.len()];
            order.places(original, &mut places, direction);
            let expected_places: Vec<u64> = expected
                .iter()
                .map(|at| u64::try_from(*at).unwrap_or(0))
                .collect();
            assert_eq!(places, expected_places);
        }
    }

    // [TYP-47]
    #[test]
    fn floats_have_nan_at_the_end_and_equal_zeros() {
        let order = |left: f64, right: f64| Double.order(left.to_bits(), right.to_bits());
        assert_eq!(order(-0.0, 0.0), Ordering::Equal);
        assert_eq!(order(f64::NAN, f64::INFINITY), Ordering::Greater);
        assert_eq!(order(1.0, f64::NAN), Ordering::Less);
        assert_eq!(order(f64::NAN, -f64::NAN), Ordering::Equal);
        assert_eq!(Signed.order(u64::MAX, 0), Ordering::Less);
    }
}
