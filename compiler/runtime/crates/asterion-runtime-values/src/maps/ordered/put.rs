//! Putting an entry into a map.

use asterion_abi::{CLOSES, Kind};
use asterion_runtime_objects::objects::MAY_CLOSE;
use asterion_runtime_objects::{memory, objects};

use crate::maps::ordered::nodes::{self, BRANCH, ENTRIES, LEAF, Node, ROOT, Reach, WIDTH};
use crate::maps::ordered::place::{Path, Place};
use crate::orders::Keyed;
use crate::{arrays, values};

/// A key and its value, and where they go in their leaf.
struct Entry {
    key: u64,
    value: u64,
    /// 1 if keys are objects.
    key_objects: u64,
    /// 1 if values are objects.
    value_objects: u64,
    place: Place,
}

/// The second half of a node that got too long, with the key for it.
struct Half {
    key: u64,
    node: u64,
}

/// The map with a value at the place that `find` gave for the key. A key that is there stays. Bit 0 of
/// `kinds` says whether keys are objects, and bit 1 whether values are.
#[must_use]
pub(super) fn put(map: u64, place: u64, key: u64, value: u64, kinds: u64) -> u64 {
    let root = objects::field(map, ROOT);
    objects::retain(root);
    let entry = Entry::new(place, key, value, kinds);
    let count = count_after(map, &entry);
    let root = put_in_root(root, Reach::Shared, &entry);
    values::fields(0, &[root, count], 0b01)
}

/// `put`, which takes the reference to the map, and changes the map itself if that was the only one.
#[must_use]
pub(crate) fn put_owned(map: u64, place: u64, key: u64, value: u64, kinds: u64) -> u64 {
    let kinds = (kinds | (kinds >> CLOSES)) & 7;
    if !objects::is_only(map) {
        let changed = put(map, place, key, value, kinds);
        objects::release(map);
        return changed;
    }
    let entry = Entry::new(place, key, value, kinds);
    let count = count_after(map, &entry);
    let root = put_in_root(objects::field(map, ROOT), Reach::Alone, &entry);
    write_root(map, root, count);
    map
}

/// The root of a tree with an entry at a place. It takes the reference to the root.
pub(super) fn put_in_tree(root: u64, around: Reach, place: u64, entry: Keyed, kinds: u64) -> u64 {
    put_in_root(
        root,
        around,
        &Entry::new(place, entry.key, entry.value, kinds),
    )
}

/// Gives a map that nothing else reaches another root, whose reference it takes.
pub(super) fn write_root(map: u64, root: u64, count: u64) {
    memory::write(map, objects::field_offset(ROOT), root);
    memory::write(map, objects::field_offset(ENTRIES), count);
    if objects::count(map) < 0 {
        objects::share(root);
    }
}

fn count_after(map: u64, entry: &Entry) -> u64 {
    let count = objects::field(map, ENTRIES);
    count.saturating_add(u64::from(!entry.place.is_there()))
}

impl Entry {
    fn new(place: u64, key: u64, value: u64, kinds: u64) -> Self {
        Self {
            key,
            value,
            key_objects: kinds & 1,
            value_objects: kinds >> 1 & 1,
            place: Place::new(place),
        }
    }
}

/// The root with the entry, or a new one above it if it got too long.
fn put_in_root(root: u64, around: Reach, entry: &Entry) -> u64 {
    let (left, half) = put_in(root, around, entry, entry.place.path(), Edge::Last);
    let Some(half) = half else {
        return left;
    };
    let first = arrays::element(objects::field(left, nodes::KEYS), 0);
    let kind = if entry.key_objects == 0 {
        Kind::Numbers
    } else {
        Kind::Objects
    };
    let keys = arrays::new(&[first, half.key], kind);
    if entry.key_objects != 0 {
        objects::release(half.key);
    }
    nodes::new(BRANCH, keys, values::object_array(&[left, half.node]))
}

/// Whether a node is the last one of all that are as deep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edge {
    Last,
    Before,
}

/// The node with the entry, and its second half if it got too long. It takes the reference to the node.
fn put_in(node: u64, around: Reach, entry: &Entry, path: Path, edge: Edge) -> (u64, Option<Half>) {
    let mut node = Node::open(node, around);
    let added = if node.tag == LEAF {
        put_in_leaf(&mut node, entry)
    } else {
        put_in_child(&mut node, entry, path, edge)
    };
    let half = match added {
        Some(added) if node.length() > WIDTH => {
            Some(cut(&mut node, added, edge, entry.key_objects))
        }
        Some(_) | None => None,
    };
    (node.done(), half)
}

/// Gives the position of the entry if it is a new one.
fn put_in_leaf(leaf: &mut Node, entry: &Entry) -> Option<u64> {
    let position = entry.place.position();
    if entry.place.is_there() {
        leaf.change_rest(|values| arrays::with_owned(values, position, entry.value));
        return None;
    }
    leaf.change_keys(|keys| arrays::insert_owned(keys, position, entry.key, entry.key_objects));
    leaf.change_rest(|values| {
        arrays::insert_owned(values, position, entry.value, entry.value_objects)
    });
    Some(position)
}

/// Gives the position of a new child if the one with the entry got too long.
fn put_in_child(branch: &mut Node, entry: &Entry, path: Path, edge: Edge) -> Option<u64> {
    let (position, path) = path.first();
    let after = position.saturating_add(1);
    let edge = if after == branch.length() {
        edge
    } else {
        Edge::Before
    };
    let half = branch.change_child(position, |child, around| {
        put_in(child, around, entry, path, edge)
    })?;
    branch.change_keys(|keys| arrays::insert_owned(keys, after, half.key, entry.key_objects));
    branch.change_rest(|children| arrays::insert_owned(children, after, half.node, 1));
    if entry.key_objects != 0 {
        objects::release(half.key);
    }
    objects::release(half.node);
    Some(after)
}

/// Takes the second half off a node that got too long because something was put in at `added`. If that is
/// the end of the map, the first part stays full: keys that come in their order would leave every node half
/// empty. Anywhere else, a node with one key would stay one, because the keys after it go to the next.
fn cut(node: &mut Node, added: u64, edge: Edge, key_objects: u64) -> Half {
    let is_end = added == WIDTH && edge == Edge::Last;
    let at = if is_end { WIDTH } else { WIDTH / 2 };
    let keys = arrays::copy(node.keys, at, u64::MAX).done();
    let rest = arrays::copy(node.rest, at, u64::MAX).done();
    node.change_keys(|keys| arrays::take_owned(keys, at, MAY_CLOSE));
    node.change_rest(|rest| arrays::take_owned(rest, at, MAY_CLOSE));
    let key = arrays::element(keys, 0);
    if key_objects != 0 {
        objects::retain(key);
    }
    Half {
        key,
        node: nodes::new(node.tag, keys, rest),
    }
}
