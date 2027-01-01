//! Where a key is, or belongs, and what is there.

use asterion_runtime_objects::objects;
use asterion_runtime_objects::pair::Pair;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::Leaf;
use crate::maps::hashed::nodes::{self, ENTRIES, NodeKind, ORDER, ROOT, WAYS, WIDTH, kind};
use crate::maps::hashed::place::{Hash, Kinds, Place, Side};
use crate::maps::hashed::small;
use crate::maps::ordered;
use crate::orders::{self, Compares, WithOrder};

/// The place of a key, or the one where it belongs, or the stop signal of a function of the program. `order`
/// is as for `ast_map_put_owned`, and counts only for a map without entries. `kinds` is as in [`Kinds`].
#[must_use]
pub(crate) fn find(map: u64, key: u64, order: u64, kinds: u64) -> Pair {
    let known = objects::field(map, ORDER);
    let search = Search {
        root: objects::field(map, ROOT),
        is_empty: objects::field(map, ENTRIES) == 0,
        key,
        kinds: Kinds::from_types(kinds),
    };
    let known = if known == 0 {
        orders::order_of_keys(order)
    } else {
        known
    };
    orders::with_keys(known, search)
}

struct Search {
    root: u64,
    is_empty: bool,
    key: u64,
    kinds: Kinds,
}

impl WithOrder for Search {
    type Result = Pair;

    #[inline]
    fn with(self, order: &mut impl Compares) -> Pair {
        if self.is_empty || kind(self.root) == NodeKind::Small {
            return self.in_small(order);
        }
        let hash = order.hash(self.key);
        if let Some(stopped) = order.stopped() {
            return stopped;
        }
        let place = self.place(hash, order);
        order.stopped().unwrap_or(Pair {
            value: place.0,
            status: 0,
        })
    }
}

impl Search {
    /// The hash that the leaf of a small map keeps for a key that is put in.
    fn hash_to_keep<Order: Compares>(&self, order: &mut Order) -> Hash {
        Hash::new(if Order::KEEPS_HASHES {
            order.hash(self.key)
        } else {
            0
        })
    }

    /// The place in the leaf of a small map.
    #[inline]
    fn in_small(&self, order: &mut impl Compares) -> Pair {
        let leaf = Leaf::of(self.root);
        let found = small::position(leaf, self.key, order);
        let place = match found {
            Ok(at) => Place::there(Hash::new(0), at, self.kinds),
            Err(at) => {
                let hash = self.hash_to_keep(order);
                Place::absent(hash, at, self.kinds)
            }
        };
        order.stopped().unwrap_or(Pair {
            value: place.0,
            status: 0,
        })
    }

    #[inline]
    fn place(&self, hash: u64, order: &mut impl Compares) -> Place {
        let (root, ordered) = nodes::sides(self.root);
        if hash == 0 {
            return self.in_order(ordered, order);
        }
        let hash = Hash::new(hash);
        let nowhere = Place::absent(hash, 0, self.kinds);
        let end = end_of_way(root, hash);
        if let Some(leaf) = end.leaf {
            let tag = leaf.tag();
            let count = tag & 31;
            let has = tag >> 10 & 3;
            let has_hashes = has & 2 != 0;
            let stride = 1 + (has & 1) + (has >> 1 & 1);
            let byte = hash.byte();
            let bytes = [objects::field(leaf.node, 0), objects::field(leaf.node, 1)];
            let mut at = None;
            for (start, word) in [0, 8].into_iter().zip(bytes) {
                let mut found = same_bytes(word, byte);
                while found != 0 {
                    let here = start + found.trailing_zeros() / 8;
                    if here >= count {
                        break;
                    }
                    let field = u32::try_from(2 + stride * here).unwrap_or(0);
                    let same_hash =
                        !has_hashes || objects::field(leaf.node, field + stride - 1) == hash.0;
                    if same_hash && order.is_same(objects::field(leaf.node, field), self.key) {
                        at = Some(here);
                        break;
                    }
                    found &= found - 1;
                }
                if at.is_some() {
                    break;
                }
            }
            if let Some(at) = at {
                return Place::there(hash, at, self.kinds);
            }
        }
        let has_room = end.has_room(hash, order);
        if has_room && ordered.is_none() {
            return nowhere;
        }
        // It can be there also if the leaf has room again since.
        let place = self.in_order(ordered, order);
        if has_room && !place.is_there() {
            return nowhere;
        }
        place
    }

    /// The place in the ordered tree, or the one in an empty tree if there is none.
    #[cold]
    fn in_order(&self, tree: Option<u64>, order: &mut impl Compares) -> Place {
        let place = tree.map_or(0, |root| ordered::place_in(root, self.key, order));
        Place::in_order(place, self.kinds)
    }
}

/// Where the way of a hash ends.
struct End {
    /// `None` if a branch has no child there.
    leaf: Option<Leaf>,
    /// The number of branches on the way.
    depth: u32,
}

impl End {
    /// Whether one more key with this hash can go here. A full leaf is split, but only if a branch takes its
    /// keys apart. For good hashes it always does. So keys that somebody made for it get no long way of
    /// branches with one child each.
    #[inline]
    fn has_room(&self, hash: Hash, order: &mut impl Compares) -> bool {
        self.leaf
            .is_none_or(|leaf| leaf.count < WIDTH || is_split(leaf, hash, self.depth, order))
    }
}

/// Whether a branch in place of a leaf would have more than one child. The first key mostly says so.
#[cold]
fn is_split(leaf: Leaf, hash: Hash, depth: u32, order: &mut impl Compares) -> bool {
    depth < WAYS
        && (0..leaf.count).any(|at| {
            let other = leaf.hash(at);
            let other = other.unwrap_or_else(|| Hash::new(order.hash(leaf.key(at))));
            other.part(depth) != hash.part(depth)
        })
}

#[inline]
fn end_of_way(root: u64, hash: Hash) -> End {
    let (mut node, mut depth) = (root, 0);
    while kind(node) == NodeKind::Branch {
        let Some(child) = Branch { node }.child_of(hash.part(depth)) else {
            return End { leaf: None, depth };
        };
        depth += 1;
        node = child;
    }
    End {
        leaf: Some(Leaf::of(node)),
        depth,
    }
}

/// The lowest bit of each byte.
const ONES: u64 = 0x0101_0101_0101_0101;
/// All bits but the highest of each byte.
const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;

/// The highest bit of each byte that is `byte`.
#[inline]
fn same_bytes(word: u64, byte: u8) -> u64 {
    let others = word ^ (ONES * u64::from(byte));
    !(((others & LOW) + LOW) | others | LOW)
}

/// The position of a key in a leaf. The bytes say where to look, eight at once.
#[inline]
pub(super) fn position(
    node: u64,
    tag: u32,
    hash: Hash,
    key: u64,
    order: &mut impl Compares,
) -> Option<u32> {
    let count = tag & 31;
    let has = tag >> 10 & 3;
    let has_hashes = has & 2 != 0;
    let stride = 1 + (has & 1) + (has >> 1 & 1);
    let byte = hash.byte();
    let bytes = [objects::field(node, 0), objects::field(node, 1)];
    for (start, word) in [0, 8].into_iter().zip(bytes) {
        let mut found = same_bytes(word, byte);
        while found != 0 {
            let at = start + found.trailing_zeros() / 8;
            if at >= count {
                return None;
            }
            let field = u32::try_from(2 + stride * at).unwrap_or(0);
            let same_hash = !has_hashes || objects::field(node, field + stride - 1) == hash.0;
            if same_hash && order.is_same(objects::field(node, field), key) {
                return Some(at);
            }
            found &= found - 1;
        }
    }
    None
}

/// The value at a place where a key is. The caller gets no reference: the map has it.
#[must_use]
pub(crate) fn value(map: u64, place: u64) -> u64 {
    let place = Place(place);
    let (root, ordered) = nodes::sides(objects::field(map, ROOT));
    if let Side::InOrder(place) = place.side() {
        return ordered.map_or(0, |root| ordered::value_in(root, place));
    }
    let leaf = end_of_way(root, place.hash()).leaf;
    leaf.map_or(0, |leaf| leaf.value(place.position()))
}

/// The key at a place where one is. The caller gets no reference: the map has it.
#[must_use]
pub(crate) fn key(map: u64, place: u64) -> u64 {
    let place = Place(place);
    let (root, ordered) = nodes::sides(objects::field(map, ROOT));
    match place.side() {
        Side::InOrder(place) => ordered.map_or(0, |root| ordered::key_in(root, place)),
        Side::Hashed => {
            let leaf = end_of_way(root, place.hash()).leaf;
            leaf.map_or(0, |leaf| leaf.key(place.position()))
        }
    }
}
