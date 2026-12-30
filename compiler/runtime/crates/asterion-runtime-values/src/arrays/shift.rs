//! Putting an element between others and taking one out, which moves all elements after it (TYP-90).

use asterion_abi::{Kind, LENGTH};
use asterion_runtime_objects::{memory, objects};

use crate::arrays::base;

/// A copy of an array with an element before the one at `position`, which is at most the length.
#[must_use]
pub fn insert(array: u64, position: u64, item: u64, objects: u64) -> u64 {
    let length = base::length(array);
    let kind = base::kind_for(array, objects);
    let longer = length.saturating_add(1);
    let result = base::allocate(longer, longer, kind);
    if kind == Kind::Objects {
        base::retain_range(array, 0, length);
        objects::retain(item);
    }
    let after = position.saturating_add(1);
    base::copy_elements(result, 0, array, 0, position);
    base::set(result, position, item);
    base::copy_elements(
        result,
        after,
        array,
        position,
        length.saturating_sub(position),
    );
    result
}

/// `insert`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn insert_owned(array: u64, position: u64, item: u64, objects: u64) -> u64 {
    if !objects::is_only(array) {
        return base::copied(array, |array| insert(array, position, item, objects));
    }
    let length = base::length(array);
    let kind = base::kind_for(array, objects);
    let changed = base::with_room(array, length.saturating_add(1), kind);
    if kind == Kind::Objects {
        objects::retain(item);
    }
    move_within(
        changed,
        position,
        position.saturating_add(1),
        length.saturating_sub(position),
    );
    base::set(changed, position, item);
    memory::write(changed, LENGTH, length.saturating_add(1));
    base::share_added(changed, position, 1);
    changed
}

/// A copy of an array without the element at `position`, which it has.
#[must_use]
pub fn remove(array: u64, position: u64) -> u64 {
    let length = base::length(array);
    let after = position.saturating_add(1);
    let shorter = length.saturating_sub(1);
    let kind = base::kind(array);
    let result = base::allocate(shorter, shorter, kind);
    if kind == Kind::Objects {
        base::retain_range(array, 0, position);
        base::retain_range(array, after, length);
    }
    base::copy_elements(result, 0, array, 0, position);
    base::copy_elements(result, position, array, after, length.saturating_sub(after));
    result
}

/// `remove`, which takes the reference to the array, and changes the array itself if that was the only one.
#[must_use]
pub fn remove_owned(array: u64, position: u64) -> u64 {
    if !objects::is_only(array) {
        return base::copied(array, |array| remove(array, position));
    }
    let length = base::length(array);
    let after = position.saturating_add(1);
    let removed = base::element(array, position);
    move_within(array, after, position, length.saturating_sub(after));
    memory::write(array, LENGTH, length.saturating_sub(1));
    if base::kind(array) == Kind::Objects {
        objects::release(removed);
    }
    array
}

/// Moves `count` elements of an array to another place in it, which has room for them.
fn move_within(array: u64, from: u64, to: u64, count: u64) {
    let place = |position: u64| usize::try_from(base::offset(position)).unwrap_or(0);
    let bytes = usize::try_from(count.saturating_mul(8)).unwrap_or(0);
    memory::copy_within(array, place(from), place(to), bytes);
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
