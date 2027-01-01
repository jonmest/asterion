//! Taking an entry out of a map.

use asterion_abi::Kind;
use asterion_runtime_objects::objects;

use crate::maps::ordered::nodes::{
    self, BRANCH, ENTRIES, KEYS, LEAF, Node, REST, ROOT, Reach, WIDTH,
};
use crate::maps::ordered::place::{Path, Place};
use crate::maps::ordered::put;
use crate::{arrays, values};

/// A node with fewer keys than this is put together with the one next to it.
pub(super) const FEW: u64 = WIDTH / 4;

/// The map without what is at a place, or the same one if nothing is there.
#[must_use]
pub(super) fn without(map: u64, place: u64) -> u64 {
    let place = Place::new(place);
    if !place.is_there() {
        objects::retain(map);
        return map;
    }
    let root = objects::field(map, ROOT);
    objects::retain(root);
    let root = remove_from_root(root, Reach::Shared, place);
    values::fields(0, &[root, count_after(map)], 0b01)
}

/// `without`, which takes the reference to the map, and changes the map itself if that was the only one.
#[must_use]
pub(crate) fn without_owned(map: u64, place: u64) -> u64 {
    if !Place::new(place).is_there() {
        return map;
    }
    if !objects::is_only(map) {
        let changed = without(map, place);
        objects::release(map);
        return changed;
    }
    let root = remove_from_root(objects::field(map, ROOT), Reach::Alone, Place::new(place));
    put::write_root(map, root, count_after(map));
    map
}

fn count_after(map: u64) -> u64 {
    objects::field(map, ENTRIES).saturating_sub(1)
}

fn length_of(node: u64) -> u64 {
    arrays::length(objects::field(node, KEYS))
}

/// The root without the entry. A branch with one child is not needed at the top.
pub(super) fn remove_from_root(root: u64, around: Reach, place: Place) -> u64 {
    let mut root = remove_from(root, around, place.path(), place.position());
    while nodes::tag_of(root) == BRANCH && length_of(root) <= 1 {
        let children = objects::field(root, REST);
        let below = if arrays::length(children) == 0 {
            let empty = || arrays::new(&[], Kind::Numbers);
            nodes::new(LEAF, empty(), empty())
        } else {
            let child = arrays::element(children, 0);
            objects::retain(child);
            child
        };
        objects::release(root);
        root = below;
    }
    root
}

/// The node without the entry. It takes the reference to the node.
fn remove_from(node: u64, around: Reach, path: Path, position: u64) -> u64 {
    let mut node = Node::open(node, around);
    if node.tag == LEAF {
        node.change_keys(|keys| arrays::remove_owned(keys, position));
        node.change_rest(|values| arrays::remove_owned(values, position));
        return node.done();
    }
    let (child, path) = path.first();
    let left = node.change_child(child, |child, around| {
        let child = remove_from(child, around, path, position);
        (child, length_of(child))
    });
    if left < FEW && node.length() > 1 {
        join(&mut node, child.saturating_sub(1));
    } else if left == 0 {
        node.change_keys(|keys| arrays::remove_owned(keys, child));
        node.change_rest(|children| arrays::remove_owned(children, child));
    }
    node.done()
}

/// Puts the child at a position and the one after it together, or gives both the same number of keys if
/// that would be too many for one.
fn join(branch: &mut Node, position: u64) {
    let after = position.saturating_add(1);
    let first = arrays::element(branch.rest, position);
    let second = arrays::element(branch.rest, after);
    let tag = nodes::tag_of(first);

    // The first key of a branch can be any smaller one, but between others it has to be the right one.
    let second_keys = objects::field(second, KEYS);
    let second_keys = if tag == BRANCH {
        arrays::with(second_keys, 0, arrays::element(branch.keys, after))
    } else {
        objects::retain(second_keys);
        second_keys
    };
    let objects_of = |array: u64| u64::from(arrays::kind(array) == Kind::Objects);
    let first_keys = objects::field(first, KEYS);
    let keys = arrays::concat(first_keys, second_keys, objects_of(second_keys));
    objects::release(second_keys);
    let (first_rest, second_rest) = (objects::field(first, REST), objects::field(second, REST));
    let rest = arrays::concat(first_rest, second_rest, objects_of(second_rest));

    let total = arrays::length(keys);
    if total <= WIDTH {
        put_child(branch, position, nodes::new(tag, keys, rest));
        branch.change_keys(|keys| arrays::remove_owned(keys, after));
        branch.change_rest(|children| arrays::remove_owned(children, after));
        return;
    }
    let half = total / 2;
    let part = |from: u64, to: u64| {
        nodes::new(
            tag,
            arrays::copy(keys, from, to).done(),
            arrays::copy(rest, from, to).done(),
        )
    };
    put_child(branch, position, part(0, half));
    put_child(branch, after, part(half, total));
    let key = arrays::element(keys, half);
    branch.change_keys(|all| arrays::with_owned(all, after, key));
    objects::release(keys);
    objects::release(rest);
}

/// Gives a branch another child at a position, whose reference it takes.
fn put_child(branch: &mut Node, position: u64, child: u64) {
    branch.change_rest(|children| arrays::with_owned(children, position, child));
    objects::release(child);
}
