//! Where the entries of a map are, in the order of their keys.
//!
//! The first walk sorts the entries, and the map keeps what it found: for each entry the number of its leaf and
//! its position there, in two bytes for a map with fewer than 4,096 leaves and in four for a larger one. The
//! leaves are counted in the order in which a walk through the branches comes to them, so another value for a
//! key changes nothing, and neither does a copy of a leaf. A key that is added or taken out does.
//!
//! The entries of the ordered tree beside the hashes are in their order already. For each of them it only says
//! that the next one comes from there.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;
use asterion_runtime_objects::once;
use asterion_runtime_objects::pair::Pair;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{BYTES, Leaf};
use crate::maps::hashed::nodes::{self, ENTRIES, NodeKind, ORDER, PLACES, ROOT, WIDTH, kind};
use crate::maps::ordered;
use crate::orders::{self, Compares, Keyed, WithOrder};
use crate::{arrays, values};

/// The leaves of a map whose places fit into two bytes are fewer than this.
const FEW_LEAVES: usize = 4_096;

/// A leaf as one word: its address, and above it what it has beside the keys, so that nobody has to look there for
/// each entry. The leaves of one map can differ: generic code does not know that the values of a set need no room.
#[derive(Debug, Clone, Copy)]
pub(super) struct Known(pub(super) u64);

/// Where the number of fields of an entry is, above the bits that an address can have.
const STRIDE: u32 = 56;
/// The bit that says that there are values.
const VALUES: u32 = 58;

impl Known {
    fn of(leaf: Leaf) -> Self {
        let has_values = u64::from(leaf.has.has_values());
        Self(leaf.node | u64::from(leaf.stride()) << STRIDE | has_values << VALUES)
    }

    pub(super) fn leaf(self) -> Leaf {
        Leaf::of(self.address())
    }

    fn address(self) -> u64 {
        self.0 & ((1 << STRIDE) - 1)
    }

    /// The key and the value at a position. The value is `Unit` if there is no room for it.
    #[inline]
    pub(super) fn entry(self, at: u32) -> [u64; 2] {
        let stride = u32::try_from(self.0 >> STRIDE & 3).unwrap_or(1);
        let field = BYTES + at * stride;
        let value = if self.0 >> VALUES & 1 == 0 {
            0
        } else {
            objects::field(self.address(), field + 1)
        };
        [objects::field(self.address(), field), value]
    }
}

/// Where the next entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Spot {
    /// In the leaf with this number, at a position.
    Leaf(usize, u32),
    /// It is the next one of the ordered tree.
    InOrder,
}

/// The place of the ordered tree among those of the leaves.
const IN_ORDER: u64 = u64::MAX;

/// What a map keeps.
#[derive(Debug, Clone, Copy)]
pub(super) enum Places {
    /// Four places in each word.
    Narrow(&'static [u64]),
    /// Two places in each word.
    Wide(&'static [u64]),
}

const NARROW: u32 = 16;
const WIDE: u32 = 32;

impl Places {
    fn of(array: u64, count: usize) -> Self {
        let length = usize::try_from(arrays::length(array)).unwrap_or(0);
        let words = values::field_words(array, length);
        if length == count.div_ceil(4) {
            Self::Narrow(words)
        } else {
            Self::Wide(words)
        }
    }

    /// Where the entry with this many entries before it is.
    #[inline]
    pub(super) fn spot(self, rank: usize) -> Spot {
        match self {
            Self::Narrow(words) => spot_in::<NARROW>(words, rank),
            Self::Wide(words) => spot_in::<WIDE>(words, rank),
        }
    }
}

/// A place that has `BITS` bits.
#[inline]
pub(super) fn spot_in<const BITS: u32>(words: &[u64], rank: usize) -> Spot {
    let each = if BITS == NARROW { 4 } else { 2 };
    let word = words.get(rank / each).copied().unwrap_or(IN_ORDER);
    let shift = if BITS == NARROW {
        rank % 4 * 16
    } else {
        rank % 2 * 32
    };
    let ends = (1 << BITS) - 1;
    let place = word >> shift & ends;
    if place == ends {
        return Spot::InOrder;
    }
    let leaf = usize::try_from(place / u64::from(WIDTH)).unwrap_or(0);
    Spot::Leaf(leaf, u32::try_from(place % u64::from(WIDTH)).unwrap_or(0))
}

/// The leaves below a node, in the order in which their numbers count.
pub(super) fn leaves_of(node: u64) -> Vec<Leaf> {
    let mut found = Vec::new();
    gather(node, &mut |leaf| found.push(leaf.leaf()));
    found
}

/// The most leaves that need no memory of their own while they are looked for.
const NEAR: usize = 64;

/// Gives the leaves below a node to a function, each as the word of a [`Known`].
pub(super) fn with_leaves<R>(node: u64, then: impl FnOnce(&[u64]) -> R) -> R {
    let mut near = [0; NEAR];
    let mut far = Vec::new();
    let mut count = 0;
    gather(node, &mut |leaf| {
        if let Some(slot) = near.get_mut(count) {
            *slot = leaf.0;
        } else {
            if count == NEAR {
                far.extend(near);
            }
            far.push(leaf.0);
        }
        count += 1;
    });
    then(near.get(..count).unwrap_or(&far))
}

fn gather(node: u64, found: &mut impl FnMut(Known)) {
    if kind(node) == NodeKind::Branch {
        for child in (Branch { node }).children() {
            gather(child, found);
        }
    } else {
        found(Known::of(Leaf::of(node)));
    }
}

/// The places that a map keeps, if somebody found them out.
pub(super) fn known(map: u64) -> Option<Places> {
    let count = usize::try_from(objects::field(map, ENTRIES)).unwrap_or(0);
    once::known(map, PLACES).map(|known| Places::of(known, count))
}

/// The places of a map with entries that is not small, which finds them out if nobody did, or the stop signal of
/// a function of the program.
pub(super) fn places(map: u64) -> Result<Places, Pair> {
    if let Some(known) = known(map) {
        return Ok(known);
    }
    let (root, _) = nodes::sides(objects::field(map, ROOT));
    with_leaves(root, |leaves| find_out(map, leaves))
}

/// Finds out the places of a map with these leaves.
pub(super) fn find_out(map: u64, leaves: &[u64]) -> Result<Places, Pair> {
    let count = usize::try_from(objects::field(map, ENTRIES)).unwrap_or(0);
    let (_, ordered) = nodes::sides(objects::field(map, ROOT));
    let mut hashed = Vec::with_capacity(count);
    let mut before = 0;
    for leaf in leaves {
        let leaf = Known(*leaf).leaf();
        for at in 0..leaf.count {
            hashed.push(Keyed {
                key: leaf.key(at),
                value: before + u64::from(at),
            });
        }
        before += u64::from(WIDTH);
    }
    let mut ordered = ordered.map_or_else(Vec::new, ordered::entries_of);
    for entry in &mut ordered {
        entry.value = IN_ORDER;
    }
    let sorting = Sorting { hashed, ordered };
    let sorted = orders::with_keys(objects::field(map, ORDER), sorting)?;
    // Somebody else can have been faster.
    let kept = once::known(map, PLACES).unwrap_or_else(|| {
        let bits = if leaves.len() < FEW_LEAVES {
            NARROW
        } else {
            WIDE
        };
        once::keep(map, PLACES, written(&sorted, bits))
    });
    Ok(Places::of(kept, count))
}

/// An array with the places, several in each word.
fn written(sorted: &[Keyed], bits: u32) -> u64 {
    let each = if bits == NARROW { 4 } else { 2 };
    let length = u64::try_from(sorted.len().div_ceil(each)).unwrap_or(0);
    let array = objects::new_array(length, Kind::Numbers);
    let words = values::field_words_mut(array, sorted.len().div_ceil(each));
    for (word, places) in words.iter_mut().zip(sorted.chunks(each)) {
        *word = places.iter().rev().fold(0, |word, entry| {
            word << bits | entry.value & ((1 << bits) - 1)
        });
    }
    array
}

struct Sorting {
    hashed: Vec<Keyed>,
    /// Those of the ordered tree, which are in their order.
    ordered: Vec<Keyed>,
}

impl WithOrder for Sorting {
    type Result = Result<Vec<Keyed>, Pair>;

    fn with(mut self, order: &mut impl Compares) -> Self::Result {
        order.sort_keys(&mut self.hashed);
        let all = if self.ordered.is_empty() {
            self.hashed
        } else {
            merged(&self.hashed, &self.ordered, order)
        };
        order.stopped().map_or(Ok(all), Err)
    }
}

/// Two parts, each in its order, as one.
fn merged(hashed: &[Keyed], ordered: &[Keyed], order: &mut impl Compares) -> Vec<Keyed> {
    let mut all = Vec::with_capacity(hashed.len().saturating_add(ordered.len()));
    let mut left = hashed.iter().copied().peekable();
    for entry in ordered {
        while let Some(before) = left.next_if(|one| order.order(one.key, entry.key).is_lt()) {
            all.push(before);
        }
        all.push(*entry);
    }
    all.extend(left);
    all
}
