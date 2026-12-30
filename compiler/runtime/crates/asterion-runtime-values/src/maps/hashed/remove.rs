//! Taking an entry out of a map.

use asterion_runtime_objects::objects;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::{self, Leaf};
use crate::maps::hashed::nodes::{self, ENTRIES, HASHED, IN_ORDER, NodeKind, ROOT, WIDTH, kind};
use crate::maps::hashed::place::{Class, Kinds, Place, Side};
use crate::maps::ordered;

/// The children of a branch become one leaf if they have at most this many entries together. It is half of
/// what a leaf has room for, so that a map does not split and join in turns.
const FEW: u32 = WIDTH / 2;

/// The map without what is at a place, or the same one if nothing is there. It takes the reference to the
/// map, and changes the map itself if that was the only one.
#[must_use]
pub(crate) fn without_owned(map: u64, place: u64) -> u64 {
    let place = Place(place);
    if !place.is_there() {
        return map;
    }
    let map = nodes::own(map);
    let root = objects::field(map, ROOT);
    let root = if let Side::InOrder(at) = place.side() {
        without_in_order(root, at)
    } else if kind(root) == NodeKind::Both {
        let root = nodes::own(root);
        let hashed = without_in(objects::field(root, HASHED), place, 0);
        nodes::store(root, HASHED, hashed, Class::Object);
        root
    } else {
        without_in(root, place, 0)
    };
    nodes::store(map, ROOT, root, Class::Object);
    let count = objects::field(map, ENTRIES);
    nodes::store(map, ENTRIES, count.saturating_sub(1), Class::Number);
    map
}

/// The root without an entry of the ordered tree, which goes as well if it has no others.
fn without_in_order(root: u64, place: u64) -> u64 {
    let root = nodes::own(root);
    let tree = ordered::without_in_tree(objects::field(root, IN_ORDER), place);
    nodes::store(root, IN_ORDER, tree, Class::Object);
    if ordered::length_of(tree) > 0 {
        return root;
    }
    let hashed = objects::field(root, HASHED);
    objects::retain(hashed);
    objects::release(root);
    hashed
}

/// The node without the entry. It takes the reference to the node, and can give an empty leaf.
fn without_in(node: u64, place: Place, depth: u32) -> u64 {
    if kind(node) != NodeKind::Branch {
        return without_in_leaf(Leaf::of(node), place);
    }
    let branch = Branch {
        node: nodes::own(node),
    };
    let part = place.hash().part(depth);
    let Some(field) = branch.field_of(part) else {
        return branch.node;
    };
    let child = without_in(objects::field(branch.node, field), place, depth + 1);
    nodes::store(branch.node, field, child, Class::Object);
    if kind(child) == NodeKind::Branch {
        return branch.node;
    }
    match Leaf::of(child).count {
        0 => without_child(branch, part, child),
        // The others are not looked at each time, as they are far away in memory.
        1..=4 => joined(branch, place.kinds()),
        _ => branch.node,
    }
}

fn without_in_leaf(leaf: Leaf, place: Place) -> u64 {
    let mut leaf = leaf.own(leaf.count);
    let at = place.position();
    let value = leaf.has.has_values().then(|| leaf.value_field(at));
    for field in [Some(leaves::key_field(at)), value].into_iter().flatten() {
        if leaf.holds_object(field) {
            objects::drop_reference(objects::field(leaf.node, field));
        }
    }
    leaf.close(at);
    // Room comes back only if there is much of it, so that a map does not get and give it in turns.
    if leaf.room > 2 && leaf.count * 3 <= leaf.room {
        return leaf.moved(Leaf::new(leaf.count, leaf.has)).node;
    }
    leaf.node
}

/// The branch without a child that is an empty leaf. A leaf that is alone then needs no branch.
fn without_child(branch: Branch, part: u32, empty: u64) -> u64 {
    branch.close(part);
    let mut left = branch.children();
    let alone = match (left.next(), left.next()) {
        (None, _) => empty,
        (Some(only), None) if kind(only) == NodeKind::Leaf => {
            objects::release(empty);
            only
        }
        _ => {
            objects::release(empty);
            return branch.node;
        }
    };
    nodes::free_shell(branch.node);
    alone
}

/// The branch, or one leaf in place of it if its children are all leaves and have few entries.
fn joined(branch: Branch, kinds: Kinds) -> u64 {
    let mut total = 0;
    for node in branch.children() {
        if kind(node) == NodeKind::Branch {
            return branch.node;
        }
        total += Leaf::of(node).count;
        if total > FEW {
            return branch.node;
        }
    }
    let Some(first) = branch.children().next().map(Leaf::of) else {
        return branch.node;
    };
    let mut leaf = Leaf::new(total, first.has);
    for other in branch.children().map(Leaf::of) {
        for entry in other.entries() {
            leaf.push(entry, kinds);
        }
        if objects::is_only(other.node) {
            nodes::free_shell(other.node);
        } else {
            nodes::retain_marked(other.node);
            objects::release(other.node);
        }
    }
    nodes::free_shell(branch.node);
    leaf.node
}
