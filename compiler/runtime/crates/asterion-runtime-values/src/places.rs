//! Places of arrays inside of the value of a variable, for changes in place (decision 0022).

use std::sync::OnceLock;

use asterion_abi::{FIELDS, Kind, PlaceStep};
use asterion_runtime_objects::{memory, objects};

/// An array without elements that every place can hold. It is static, so letting go of it does nothing.
pub(crate) fn nothing() -> u64 {
    static NOTHING: OnceLock<u64> = OnceLock::new();
    *NOTHING.get_or_init(|| {
        let array = objects::new_array(0, Kind::Numbers);
        objects::make_static(array);
        array
    })
}

/// Takes the reference to an array out of its place and puts an empty array there, if nothing else
/// can reach the place: every record and array on the way from `object` has only the reference of
/// the one before it. The caller has a reference to the array of its own, which is then the only
/// one if nothing else has the array. `position` is that of the element on the way.
pub fn empty(object: u64, path: u64, position: u64) {
    let mut around = object;
    let mut left = path;
    while let Some((step, rest)) = PlaceStep::first(left) {
        if step != PlaceStep::Cell && !objects::is_only(around) {
            return;
        }
        let field = |field: u32| around.wrapping_add(u64::from(field) * 8);
        let (object, offset) = match step {
            PlaceStep::Cell => (around, FIELDS),
            PlaceStep::Field(number) => (field(number), FIELDS),
            PlaceStep::Element => (objects::elements(around).wrapping_add(position * 8), 0),
        };
        let inside = memory::read(object, offset);
        if rest == 0 {
            memory::write(object, offset, nothing());
            objects::release(inside);
            return;
        }
        (around, left) = (inside, rest);
    }
}

#[cfg(test)]
mod tests {
    use asterion_abi::{Kind, PlaceStep};
    use asterion_runtime_objects::{memory, objects};

    use super::empty;
    use crate::{arrays, values};

    /// A record with an array of three numbers in its second field, and the array, with a reference
    /// of its own.
    fn record() -> (u64, u64) {
        let array = objects::new_array(3, Kind::Numbers);
        objects::retain(array);
        (values::fields(0, &[7, array], 0b10), array)
    }

    fn length_in(record: u64) -> u64 {
        arrays::length(memory::read(record, objects::field_offset(1)))
    }

    // [EXP-07]
    #[test]
    fn an_array_leaves_its_place_only_if_nothing_else_reaches_it() {
        let path = PlaceStep::path(&[PlaceStep::Element, PlaceStep::Field(1)]).unwrap_or(0);
        let (first, array) = record();
        let outer = arrays::push(objects::new_array(0, Kind::Objects), first, 1);
        // The variable `first` is one more reference to the record.
        empty(outer, path, 0);
        assert_eq!((objects::count(array), length_in(first)), (2, 3));
        objects::release(first);
        empty(outer, path, 0);
        assert_eq!((objects::count(array), length_in(first)), (1, 0));
        objects::release(outer);
        assert_eq!(objects::count(array), 1);
    }

    // [EXP-07], [EFF-33]
    #[test]
    fn a_cell_that_others_share_gives_its_array_away_and_shares_what_is_added() {
        let array = objects::new_array(0, Kind::Objects);
        objects::retain(array);
        let cell = values::fields(0, &[array], 1);
        objects::retain(cell);
        objects::share(cell);
        empty(cell, PlaceStep::path(&[PlaceStep::Cell]).unwrap_or(0), 0);
        assert_eq!(objects::count(array), -1);
        let (item, inner) = record();
        let roomy = arrays::push_owned(array, item, 1);
        objects::share(roomy);
        let (second, second_inner) = record();
        let changed = arrays::push_owned(roomy, second, 1);
        assert_eq!(arrays::length(changed), 2);
        assert!(objects::count(inner) < 0 && objects::count(second_inner) < 0);
    }
}
