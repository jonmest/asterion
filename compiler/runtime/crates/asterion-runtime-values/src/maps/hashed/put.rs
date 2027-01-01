//! Putting an entry into a map.

use asterion_abi::LAST_ORDER_TAG;
use asterion_runtime_objects::objects;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{Columns, Entry, Leaf};
use crate::maps::hashed::nodes::{
    self, ENTRIES, HASHED, IN_ORDER, NodeKind, ORDER, ROOT, TOO_MANY, WIDTH, kind,
};
use crate::maps::hashed::place::{Class, Hash, Kinds, Place, Side};
use crate::maps::hashed::small;
use crate::maps::ordered;
use crate::orders::{self, Compares, WithOrder};

/// The map with a value at the place that `find` gave for the key. A key that is there stays. It takes the
/// reference to the map, and changes the map itself if that was the only one. The key and the value stay the
/// caller's. `order` is the tag of an `Order`, or the evidence for `Ord` of the keys.
#[must_use]
pub(crate) fn put_owned(map: u64, place: u64, key: u64, value: u64, order: u64) -> u64 {
    let place = Place(place);
    if place.is_there() && place.side() == Side::Hashed {
        return put_existing(map, place, value);
    }
    let map = with_order(nodes::own_map(map), order);
    if !place.is_there() {
        nodes::forget_places(map);
    }
    let root = objects::field(map, ROOT);
    let is_empty = objects::field(map, ENTRIES) == 0;
    let entry = Entry {
        key,
        value,
        hash: place.hash().0,
    };
    let root = orders::with_keys(
        objects::field(map, ORDER),
        Putting {
            root,
            entry,
            place,
            is_empty,
        },
    );
    nodes::store(map, ROOT, root, Class::Object);
    if !place.is_there() {
        let count = objects::field(map, ENTRIES);
        nodes::store(map, ENTRIES, count.saturating_add(1), Class::Number);
    }
    map
}

/// The map with another value at a place where a key is. It takes the reference to the map, and changes the
/// map itself if that was the only one.
fn put_existing(map: u64, place: Place, value: u64) -> u64 {
    let map = nodes::own_map(map);
    place.kinds().values().retain(value);
    let root = objects::field(map, ROOT);
    let changed = replace_in(root, place, value, 0);
    if changed != root {
        nodes::store(map, ROOT, changed, Class::Object);
    }
    map
}

/// The node with another value at the place of an existing key. It takes the reference to the node.
fn replace_in(node: u64, place: Place, value: u64, depth: u32) -> u64 {
    let tag = nodes::tag_of(node);
    match nodes::kind_of(tag) {
        NodeKind::Branch => {
            let branch = Branch {
                node: nodes::own(node),
            };
            let part = place.hash().part(depth);
            let Some(child) = branch.child_of(part) else {
                return branch.node;
            };
            let changed = replace_in(child, place, value, depth + 1);
            if changed != child {
                nodes::store(branch.node, part, changed, Class::Object);
            }
            branch.node
        }
        NodeKind::Both => {
            let root = nodes::own(node);
            let hashed = objects::field(root, HASHED);
            let changed = replace_in(hashed, place, value, depth);
            if changed != hashed {
                nodes::store(root, HASHED, changed, Class::Object);
            }
            root
        }
        NodeKind::Leaf | NodeKind::Small => replace_leaf(node, tag, place, value),
    }
}

/// The leaf with another value at a place where a key is.
fn replace_leaf(node: u64, tag: u32, place: Place, value: u64) -> u64 {
    let leaf = Leaf::with_tag(node, tag);
    let class = place.kinds().values();
    if class == Class::Number && leaf.has.has_values() && objects::is_only(node) {
        objects::set_field(node, leaf.value_field(place.position()), value);
        return node;
    }
    let leaf = leaf.own(leaf.count);
    leaf.replace_value(place.position(), value, class);
    leaf.node
}

/// The map, which can change, with the order of its keys if it had none.
#[inline]
pub(super) fn with_order(map: u64, order: u64) -> u64 {
    if objects::field(map, ORDER) != 0 {
        map
    } else {
        set_order(map, order)
    }
}

#[cold]
fn set_order(map: u64, order: u64) -> u64 {
    let order = orders::order_of_keys(order);
    let class = if order > LAST_ORDER_TAG {
        Class::Object
    } else {
        Class::Number
    };
    class.retain(order);
    nodes::store(map, ORDER, order, class);
    map
}

struct Putting {
    root: u64,
    entry: Entry,
    place: Place,
    is_empty: bool,
}

impl WithOrder for Putting {
    type Result = u64;

    fn with(self, order: &mut impl Compares) -> u64 {
        let Side::InOrder(place) = self.place.side() else {
            return self.beside_the_ordered(order);
        };
        in_the_ordered(self.root, place, self.entry, self.place.kinds())
    }
}

impl Putting {
    /// The root with the entry in the leaf that the hash leads to.
    fn beside_the_ordered(self, order: &mut impl Compares) -> u64 {
        let Self {
            root,
            entry,
            place,
            is_empty,
        } = self;
        place.kinds().values().retain(entry.value);
        if !place.is_there() {
            place.kinds().keys().retain(entry.key);
        }
        let mut way = Way {
            place,
            depth: 0,
            order,
        };
        if is_empty {
            objects::release(root);
            let leaf = Leaf::small(1, way.columns());
            return small::with(leaf, 0, entry, place.kinds()).node;
        }
        if kind(root) == NodeKind::Small {
            return way.put_in_small(Leaf::of(root), entry);
        }
        if kind(root) != NodeKind::Both {
            return way.put(root, entry);
        }
        let root = nodes::own(root);
        let hashed = way.put(objects::field(root, HASHED), entry);
        nodes::store(root, HASHED, hashed, Class::Object);
        root
    }
}

/// The root with the entry in the ordered tree, which gets one if it had none.
fn in_the_ordered(root: u64, place: u64, entry: Entry, kinds: Kinds) -> u64 {
    let root = if kind(root) == NodeKind::Both {
        nodes::own(root)
    } else {
        nodes::both(root, ordered::empty())
    };
    let tree = objects::field(root, IN_ORDER);
    let tree = ordered::put_in_tree(tree, place, entry.keyed(), kinds.in_order());
    nodes::store(root, IN_ORDER, tree, Class::Object);
    root
}

/// The way to the leaf of a hash, from the root on.
struct Way<'order, Order> {
    place: Place,
    depth: u32,
    /// Hashes the keys of a leaf that is split, if they are numbers or texts.
    order: &'order mut Order,
}

impl<Order: Compares> Way<'_, Order> {
    /// The node with the entry. It takes the references to the node and to what is in the entry.
    fn put(&mut self, node: u64, entry: Entry) -> u64 {
        if kind(node) != NodeKind::Branch {
            return self.put_in_leaf(Leaf::of(node), entry);
        }
        let part = Hash(entry.hash).part(self.depth);
        self.depth += 1;
        let branch = Branch {
            node: nodes::own(node),
        };
        let Some(child) = branch.child_of(part) else {
            let mut leaf = Leaf::new(1, self.columns());
            leaf.push(entry, self.place.kinds());
            return branch.with(part, leaf.node).node;
        };
        let child = self.put(child, entry);
        nodes::store(branch.node, part, child, Class::Object);
        branch.node
    }

    fn columns(&self) -> Columns {
        Columns::for_keys::<Order>(self.place.kinds())
    }

    fn put_in_small(&mut self, leaf: Leaf, entry: Entry) -> u64 {
        let (at, kinds) = (self.place.position(), self.place.kinds());
        if self.place.is_there() {
            let leaf = leaf.own(leaf.count);
            leaf.replace_value(at, entry.value, kinds.values());
            return leaf.node;
        }
        if leaf.count < WIDTH {
            return small::with(leaf.own(leaf.count + 1), at, entry, kinds).node;
        }
        self.grown(leaf, entry)
    }

    /// The root of a map that is not small any more, from the entries of its leaf and one more.
    #[cold]
    fn grown(&mut self, leaf: Leaf, entry: Entry) -> u64 {
        let kinds = self.place.kinds();
        let mut all: Vec<Entry> = leaf.entries().collect();
        leaf.given_away();
        let at = usize::try_from(self.place.position()).unwrap_or(0);
        all.insert(at.min(all.len()), entry);
        if !Order::KEEPS_HASHES {
            for own in &mut all {
                own.hash = Hash::new(self.order.hash(own.key)).0;
            }
        }
        let (mut hashed, mut in_order): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|own| own.hash != 0);
        let part = |own: &Entry| Hash(own.hash).part(0);
        let first = hashed.first().map(part);
        if hashed.len() > usize::try_from(WIDTH).unwrap_or(0)
            && hashed.iter().all(|own| Some(part(own)) == first)
        {
            // No branch takes them apart. The last one goes where more of them would.
            in_order.extend(hashed.pop());
        }
        let root = if hashed.is_empty() {
            Leaf::new(0, Columns::none()).node
        } else {
            self.built(&mut hashed, 0)
        };
        if in_order.is_empty() {
            return root;
        }
        nodes::both(
            root,
            ordered::of_few(in_order.iter().map(Entry::keyed), kinds.in_order()),
        )
    }

    fn put_in_leaf(&mut self, leaf: Leaf, entry: Entry) -> u64 {
        let kinds = self.place.kinds();
        if self.place.is_there() {
            let leaf = leaf.own(leaf.count);
            leaf.replace_value(self.place.position(), entry.value, kinds.values());
            return leaf.node;
        }
        if leaf.room == 0 {
            // That of a map whose keys have no hash so far.
            objects::release(leaf.node);
            let mut leaf = Leaf::new(1, self.columns());
            leaf.push(entry, kinds);
            return leaf.node;
        }
        if leaf.count < WIDTH {
            let mut leaf = leaf.own(leaf.count + 1);
            leaf.push(entry, kinds);
            return leaf.node;
        }
        self.split(leaf, entry)
    }

    /// A branch with the entries of a full leaf and one more.
    #[cold]
    fn split(&mut self, leaf: Leaf, entry: Entry) -> u64 {
        let mut all = [Entry::default(); TOO_MANY];
        for (slot, mut own) in all.iter_mut().zip(leaf.entries()) {
            if !Order::KEEPS_HASHES {
                own.hash = Hash::new(self.order.hash(own.key)).0;
            }
            *slot = own;
        }
        if let Some(last) = all.last_mut() {
            *last = entry;
        }
        leaf.given_away();
        self.built(&mut all, self.depth)
    }

    /// The node for some entries, whose references it takes.
    fn built(&self, entries: &mut [Entry], depth: u32) -> u64 {
        let count = u32::try_from(entries.len()).unwrap_or(0);
        if count <= WIDTH {
            let mut leaf = Leaf::new(count, self.columns());
            for entry in entries {
                leaf.push(*entry, self.place.kinds());
            }
            return leaf.node;
        }
        let part = |entry: &Entry| Hash(entry.hash).part(depth);
        entries.sort_unstable_by_key(part);
        let groups = entries.chunk_by_mut(|one, other| part(one) == part(other));
        let mut branch = Branch::new();
        for group in groups {
            let of = group.first().map_or(0, part);
            branch = branch.with(of, self.built(group, depth + 1));
        }
        branch.node
    }
}
