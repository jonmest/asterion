//! Putting an entry into a map.

use asterion_abi::LAST_ORDER_TAG;
use asterion_runtime_objects::objects;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{Columns, Entry, Leaf};
use crate::maps::hashed::nodes::{
    self, ENTRIES, HASHED, IN_ORDER, NodeKind, ORDER, ROOT, TOO_MANY, WIDTH, kind,
};
use crate::maps::hashed::place::{Class, Hash, Kinds, Place, Side};
use crate::maps::ordered;
use crate::orders::{self, Compares, Keyed, WithOrder};

/// The map with a value at the place that `find` gave for the key. A key that is there stays. It takes the
/// reference to the map, and changes the map itself if that was the only one. The key and the value stay the
/// caller's. `order` is the tag of an `Order`, or the evidence for `Ord` of the keys.
#[must_use]
pub(crate) fn put_owned(map: u64, place: u64, key: u64, value: u64, order: u64) -> u64 {
    let place = Place(place);
    let map = with_order(nodes::own(map), order);
    let root = objects::field(map, ROOT);
    let entry = Entry {
        key,
        value,
        hash: place.hash().0,
    };
    let root = orders::with_keys(objects::field(map, ORDER), Putting { root, entry, place });
    nodes::store(map, ROOT, root, Class::Object);
    if !place.is_there() {
        let count = objects::field(map, ENTRIES);
        nodes::store(map, ENTRIES, count.saturating_add(1), Class::Number);
    }
    map
}

/// The map, which can change, with the order of its keys if it had none.
pub(super) fn with_order(map: u64, order: u64) -> u64 {
    if objects::field(map, ORDER) == 0 {
        let order = orders::order_of_keys(order);
        let class = if order > LAST_ORDER_TAG {
            Class::Object
        } else {
            Class::Number
        };
        class.retain(order);
        nodes::store(map, ORDER, order, class);
    }
    map
}

struct Putting {
    root: u64,
    entry: Entry,
    place: Place,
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
        let Self { root, entry, place } = self;
        place.kinds().values().retain(entry.value);
        if !place.is_there() {
            place.kinds().keys().retain(entry.key);
        }
        let mut way = Way {
            place,
            depth: 0,
            order,
        };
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
    let tree = ordered::put_in_tree(
        tree,
        place,
        Keyed {
            key: entry.key,
            value: entry.value,
        },
        kinds.in_order(),
    );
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
        let Some(field) = branch.field_of(part) else {
            let mut leaf = Leaf::new(1, self.columns());
            leaf.push(entry, self.place.kinds());
            return branch.with(part, leaf.node).node;
        };
        let child = self.put(objects::field(branch.node, field), entry);
        nodes::store(branch.node, field, child, Class::Object);
        branch.node
    }

    fn columns(&self) -> Columns {
        Columns::for_keys::<Order>(self.place.kinds())
    }

    fn put_in_leaf(&mut self, leaf: Leaf, entry: Entry) -> u64 {
        let kinds = self.place.kinds();
        if self.place.is_there() {
            let leaf = leaf.own(leaf.count);
            leaf.replace_value(self.place.position(), entry.value, kinds.values());
            return leaf.node;
        }
        if leaf.room == 0 {
            // The one of a new map, which has nothing.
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
        if objects::is_only(leaf.node) {
            nodes::free_shell(leaf.node);
        } else {
            nodes::retain_marked(leaf.node);
            objects::release(leaf.node);
        }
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
        let mut branch = Branch::new(4);
        for group in groups {
            let of = group.first().map_or(0, part);
            branch = branch.with(of, self.built(group, depth + 1));
        }
        branch.node
    }
}
