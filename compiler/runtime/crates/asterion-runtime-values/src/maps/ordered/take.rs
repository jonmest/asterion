//! Taking a value out of a map before another one is put there.

use asterion_runtime_objects::{memory, objects};

use crate::maps::ordered::find;
use crate::maps::ordered::nodes::{BRANCH, REST, ROOT};
use crate::maps::ordered::place::Place;
use crate::{arrays, places, values};

/// The value at a place where a key is, for somebody who puts another one there next. `objects` is 1 if values are
/// objects.
///
/// `map.update(key, change)` gives the old value to `change`. If the map still had it, an array in it would be copied
/// each time that `change` adds to it. So if nothing else reaches the place, the value leaves the map, and an empty array
/// is there until `put_owned` comes, or until the map goes away because `change` never gave a value.
#[must_use]
pub(crate) fn take(map: u64, place: u64, objects: u64) -> u64 {
    if objects != 0
        && let Some(values) = own_values(map, Place::new(place))
    {
        let offset = arrays::offset(Place::new(place).position());
        let value = memory::read(values, offset);
        memory::write(values, offset, places::nothing());
        return value;
    }
    find::value(map, place, objects)
}

/// The array of values in the leaf that a place is in, if everything on the way has only one reference.
fn own_values(map: u64, place: Place) -> Option<u64> {
    let only = |object: u64| objects::is_only(object).then_some(object);
    let mut node = only(objects::field(only(map)?, ROOT))?;
    let mut path = place.path();
    while values::tag(node) == BRANCH {
        let children = only(objects::field(node, REST))?;
        let (child, rest) = path.first();
        if child >= arrays::length(children) {
            return None;
        }
        node = only(arrays::element(children, child))?;
        path = rest;
    }
    only(objects::field(node, REST))
}
