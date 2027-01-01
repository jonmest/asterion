//! Taking a value out of a map before another one is put there.

use asterion_runtime_objects::objects::{self, Own};

use crate::maps::ordered::find;
use crate::maps::ordered::nodes::{self, BRANCH, REST, ROOT};
use crate::maps::ordered::place::Place;
use crate::{arrays, places};

/// The value at a place where a key is, for somebody who puts another one there next. `objects` is 1 if values are
/// objects.
///
/// `map.update(key, change)` gives the old value to `change`. If the map still had it, an array in it would be copied
/// each time that `change` adds to it. So if nothing else reaches the place, the value leaves the map, and an empty array
/// is there until `put_owned` comes, or until the map goes away because `change` never gave a value.
#[must_use]
pub(crate) fn take(map: u64, place: u64, objects: u64) -> u64 {
    if objects != 0
        && let Some(mut values) = own_values(map, Place::new(place))
    {
        let position = Place::new(place).position();
        let value = arrays::element(values.array(), position);
        values.set(position, places::nothing());
        return value;
    }
    let value = find::value(map, place);
    if objects != 0 {
        objects::retain(value);
    }
    value
}

/// The array of values in the leaf that a place is in, if everything on the way has only one reference.
fn own_values(map: u64, place: Place) -> Option<Own> {
    let only = |object: u64| objects::is_only(object).then_some(object);
    let mut node = only(objects::field(only(map)?, ROOT))?;
    let mut path = place.path();
    while nodes::tag_of(node) == BRANCH {
        let children = Own::of(objects::field(node, REST))?.done();
        let (child, rest) = path.first();
        if child >= arrays::length(children) {
            return None;
        }
        node = only(arrays::element(children, child))?;
        path = rest;
    }
    Own::of(objects::field(node, REST))
}
