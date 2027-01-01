//! Taking an entry out of a map.

use asterion_runtime_objects::objects;

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::leaves::Leaf;
use crate::maps::hashed::nodes::{
    self, ENTRIES, HASHED, IN_ORDER, NodeKind, ORDER, ROOT, WIDTH, kind,
};
use crate::maps::hashed::place::{Class, Kinds, Place, Side};
use crate::maps::hashed::small;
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
    let map = nodes::own_map(map);
    nodes::forget_places(map);
    let root = objects::field(map, ROOT);
    let old_root = root;
    let root = if kind(root) == NodeKind::Small {
        small::without(Leaf::of(root), place.position())
    } else if let Side::InOrder(at) = place.side() {
        without_in_order(root, at)
    } else if kind(root) == NodeKind::Both {
        let root = nodes::own(root);
        let hashed = objects::field(root, HASHED);
        let hashed = if place.kinds().all_numbers() {
            without_in::<true>(hashed, place, 0)
        } else {
            without_in::<false>(hashed, place, 0)
        };
        if hashed != objects::field(root, HASHED) {
            nodes::store(root, HASHED, hashed, Class::Object);
        }
        root
    } else if place.kinds().all_numbers() {
        without_in::<true>(root, place, 0)
    } else {
        without_in::<false>(root, place, 0)
    };
    let root = small::again(root, objects::field(map, ORDER));
    if root != old_root {
        nodes::store(map, ROOT, root, Class::Object);
    }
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

/// The node without the entry. It takes the reference to the node, and can give an empty leaf. When
/// `NUMBERS` is set, the keys and values of the leaf are numbers, so no mask has references to count.
fn without_in<const NUMBERS: bool>(node: u64, place: Place, depth: u32) -> u64 {
    let tag = nodes::tag_of(node);
    if nodes::kind_of(tag) != NodeKind::Branch {
        return without_in_leaf::<NUMBERS>(Leaf::with_tag(node, tag), place);
    }
    let branch = Branch {
        node: nodes::own(node),
    };
    let part = place.hash().part(depth);
    let Some(old) = branch.child_of(part) else {
        return branch.node;
    };
    let child = without_in::<NUMBERS>(old, place, depth + 1);
    if child != old {
        nodes::store(branch.node, part, child, Class::Object);
    }
    let child_tag = nodes::tag_of(child);
    if nodes::kind_of(child_tag) == NodeKind::Branch {
        return branch.node;
    }
    match child_tag & 31 {
        0 => without_child(branch, part, child),
        // The others are not looked at each time, as they are far away in memory.
        1..=4 => joined(branch, place.kinds()),
        _ => branch.node,
    }
}

fn without_in_leaf<const NUMBERS: bool>(leaf: Leaf, place: Place) -> u64 {
    let mut leaf = leaf.own(leaf.count);
    let at = place.position();
    if NUMBERS {
        leaf.remove_number(at);
    } else {
        leaf.drop_entry(at);
        leaf.close(at);
    }
    leaf.fitting().node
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
        other.given_away();
    }
    nodes::free_shell(branch.node);
    leaf.node
}
