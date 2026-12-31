//! Putting an element between others and taking one out, which moves all elements after it (TYP-90).

use asterion_abi::Kind;
use asterion_runtime_objects::objects::{self, Own};

use crate::arrays::base;

/// A copy of an array with an element before the one at `position`, which is at most the length.
#[must_use]
pub fn insert(array: u64, position: u64, item: u64, objects: u64) -> u64 {
    let length = base::length(array);
    let kind = base::kind_for(array, objects);
    let mut result = Own::new(length.saturating_add(1), kind);
    if kind == Kind::Objects {
        base::retain_range(array, 0, length);
        objects::retain(item);
    }
    let after = position.saturating_add(1);
    result.copy_from(0, array, 0, position);
    result.set(position, item);
    result.copy_from(after, array, position, length.saturating_sub(position));
    result.done()
}

/// `insert`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn insert_owned(array: u64, position: u64, item: u64, objects: u64) -> u64 {
    let Some(own) = Own::of(array) else {
        return base::copied(array, |array| insert(array, position, item, objects));
    };
    let length = base::length(array);
    let kind = base::kind_for(array, objects);
    let mut changed = base::with_room(own, length.saturating_add(1), kind);
    if kind == Kind::Objects {
        objects::retain(item);
    }
    let after = position.saturating_add(1);
    changed.move_within(position, after, length.saturating_sub(position));
    changed.set(position, item);
    changed.set_length(length.saturating_add(1));
    base::share_added(&changed, position, 1);
    changed.done()
}

/// A copy of an array without the element at `position`, which it has.
#[must_use]
pub fn remove(array: u64, position: u64) -> u64 {
    let length = base::length(array);
    let after = position.saturating_add(1);
    let kind = base::kind(array);
    let mut result = Own::new(length.saturating_sub(1), kind);
    if kind == Kind::Objects {
        base::retain_range(array, 0, position);
        base::retain_range(array, after, length);
    }
    result.copy_from(0, array, 0, position);
    result.copy_from(position, array, after, length.saturating_sub(after));
    result.done()
}

/// `remove`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn remove_owned(array: u64, position: u64) -> u64 {
    let Some(mut own) = Own::of(array) else {
        return base::copied(array, |array| remove(array, position));
    };
    let length = base::length(array);
    let after = position.saturating_add(1);
    let removed = base::element(array, position);
    own.move_within(after, position, length.saturating_sub(after));
    own.set_length(length.saturating_sub(1));
    if base::kind(array) == Kind::Objects {
        objects::release(removed);
    }
    own.done()
}

#[cfg(test)]
mod tests {
    use asterion_abi::Kind;
    use asterion_runtime_objects::objects;

    use super::{insert, insert_owned, remove, remove_owned};
    use crate::arrays::base;
    use crate::text;

    // [TYP-90]
    #[test]
    fn an_element_goes_between_others_and_out_again() {
        let array = base::new(&[1, 2, 4], Kind::Numbers);
        let longer = insert(array, 2, 3, 0);
        assert_eq!(base::elements(longer), [1, 2, 3, 4]);
        assert_eq!(base::elements(array), [1, 2, 4]);
        let same = insert_owned(longer, 4, 5, 0);
        assert_eq!(base::elements(same), [1, 2, 3, 4, 5]);
        let shorter = remove_owned(same, 0);
        assert_eq!((same, base::elements(shorter)), (shorter, vec![2, 3, 4, 5]));
        objects::retain(same);
        let copied = remove_owned(same, 3);
        assert_ne!(copied, same);
        assert_eq!(base::elements(copied), [2, 3, 4]);
        for object in [array, shorter, copied] {
            objects::release(object);
        }
    }

    // [TYP-90]
    #[test]
    fn many_elements_move() {
        for length in [7, 8, 9, 63, 64, 65, 300] {
            let mut array = base::new(&[], Kind::Numbers);
            let mut model = Vec::new();
            for (position, item) in (0..length).zip(100..) {
                let position = position / 3;
                array = insert_owned(array, position, item, 0);
                model.insert(usize::try_from(position).unwrap(), item);
            }
            assert_eq!(base::elements(array), model);
            objects::release(array);
        }
    }

    // [TYP-90]
    #[test]
    fn an_array_of_objects_keeps_the_right_counts() {
        let item = text::new("a");
        let array = base::new(&[item, item], Kind::Objects);
        let longer = insert(array, 1, item, 1);
        assert_eq!(objects::count(item), 6);
        let shorter = remove(longer, 0);
        assert_eq!(objects::count(item), 8);
        for object in [array, longer, shorter] {
            objects::release(object);
        }
        assert_eq!(objects::count(item), 1);
        objects::release(item);
    }
}
