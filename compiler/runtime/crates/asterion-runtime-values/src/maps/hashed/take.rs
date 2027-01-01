//! Taking a value out of its place, to put another one there.

use asterion_abi::MASK;
use asterion_runtime_objects::{memory, objects};

use crate::maps::hashed::branches::Branch;
use crate::maps::hashed::find;
use crate::maps::hashed::leaves::Leaf;
use crate::maps::hashed::nodes::{HASHED, NodeKind, ROOT, kind};
use crate::maps::hashed::place::{Class, Place, Side};

/// The value at the place of a key that is there, which belongs to the caller. If nothing else reaches the
/// map or a node on the way, the value is moved out, and its field is 0 and holds no object until `put_owned`
/// fills the place again. Otherwise the map keeps it, and it has one more reference.
#[must_use]
pub(crate) fn take(map: u64, place: u64) -> u64 {
    let at = Place(place);
    if at.kinds().values() == Class::Object
        && at.side() == Side::Hashed
        && let Some(leaf) = own_leaf(map, at)
    {
        let field = leaf.value_field(at.position());
        if leaf.has.has_values() && leaf.holds_object(field) {
            // `put_owned` comes next, and lets the map forget what it keeps of its entries.
            let taken = objects::field(leaf.node, field);
            objects::set_field(leaf.node, field, 0);
            let mask = memory::read(leaf.node, MASK);
            memory::write(leaf.node, MASK, mask & !(1 << field));
            return taken;
        }
    }
    let value = find::value(map, place);
    at.kinds().values().retain(value);
    value
}

/// The leaf of a place, if nothing else reaches the map, the leaf, and all between them.
fn own_leaf(map: u64, place: Place) -> Option<Leaf> {
    let is_own = |object: u64| objects::is_only(object).then_some(object);
    let mut node = is_own(objects::field(is_own(map)?, ROOT))?;
    if kind(node) == NodeKind::Both {
        node = is_own(objects::field(node, HASHED))?;
    }
    let mut depth = 0;
    while kind(node) == NodeKind::Branch {
        let field = Branch { node }.field_of(place.hash().part(depth))?;
        node = is_own(objects::field(node, field))?;
        depth += 1;
    }
    Some(Leaf::of(node))
}
