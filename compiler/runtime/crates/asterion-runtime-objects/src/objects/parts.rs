//! The parts of arrays, and the free places behind an array that others have too (EXP-07, decision 0121).
//!
//! The word behind the last place of a grown whole says how many places were taken behind its own elements, and how many
//! parts it has. When the last part is gone, so is what is in these places, and they are free again. As long as there is
//! one, all of it stays, also what only another part had.

use std::sync::atomic::Ordering;

use asterion_abi::{ELEMENTS, Kind, LENGTH, SHAPE, STATIC};

use crate::objects::arrays::{self, EMPTYING, GROWN, ONE_PART, PART, SECRET, TAKEN, WHOLE, WIDE};
use crate::objects::{base, header};
use crate::{memory, objects};

/// The bit that says of elements that something in them is closed as soon as nobody has it any more, such as a file. It
/// is that of the first type in a word about types, whose bit 0 says whether they are objects.
const CLOSES: u64 = 1 << asterion_abi::CLOSES;

/// What says of elements that something in them can be closed, for code that does not know what they are, or wants a
/// copy.
pub const MAY_CLOSE: u64 = 1 | CLOSES;

/// The size of a part, in bytes.
const PART_BYTES: u64 = 40;

/// Free places behind an array that others have too, which only the caller has now.
#[derive(Debug)]
pub struct Behind {
    array: u64,
    whole: u64,
    count: u64,
    /// The array is a part that only the caller has, so it can become longer itself.
    is_ours: bool,
    /// The elements are objects, as the shape of the whole said.
    objects: bool,
    /// The whole is shared by tasks, as its count said.
    shared: bool,
}

impl Behind {
    /// Takes `count` places right behind an array, for elements of a kind. `None` if there are none, or somebody was
    /// faster. `holds` says what the elements are: nobody shares what is closed when its last owner is gone, because
    /// it would live as long as all who have a part of the same whole.
    #[must_use]
    pub fn of(array: u64, count: u64, kind: Kind, holds: u64) -> Option<Behind> {
        let whole = arrays::whole_of(array);
        let shape = arrays::shape(whole);
        let fits = shape & (0xff | GROWN | SECRET) == kind.code() | GROWN;
        let whole_count = objects::count(whole);
        if !fits || can_close(holds) || whole_count == STATIC {
            return None;
        }
        let end = arrays::start_in(whole, array) + arrays::length(array);
        let taken = end.checked_sub(arrays::length(whole))?;
        if end + count > shape >> 32 {
            return None;
        }
        let places = memory::atomic_word(arrays::taken_place_with(whole, shape), 0);
        // Tasks that share the whole can do this at the same time, and one of them gets the places. Whoever sees the
        // new number has nothing to do with what is in them: a part comes to others in another way.
        let before = places.load(Ordering::Relaxed);
        if before % ONE_PART != taken {
            return None;
        }
        let is_ours = whole != array && objects::is_only(array);
        let new = before + count + if is_ours { 0 } else { ONE_PART };
        let shared = whole_count < 0;
        if shared {
            // Before the places are taken, because whoever sees them looks at this first.
            memory::atomic_word(whole, SHAPE).fetch_or(TAKEN, Ordering::Relaxed);
            // Another task that makes or loses a part at this moment is a reason to copy as well. That is rare.
            let (yes, no) = (Ordering::AcqRel, Ordering::Relaxed);
            places.compare_exchange(before, new, yes, no).ok()?;
        } else {
            memory::write(whole, SHAPE, shape | TAKEN);
            places.store(new, Ordering::Relaxed);
        }
        Some(Behind {
            array,
            whole,
            count,
            is_ours,
            objects: shape & 0xff == Kind::Objects.code(),
            shared,
        })
    }

    /// Puts an element into one of the places, counted from zero. It takes the reference to an object.
    pub fn set(&mut self, position: u64, word: u64) {
        let end = arrays::length(self.array);
        if self.objects {
            base::check_closes_nothing(word);
            if self.shared {
                // Another task can be the one that lets go of it.
                objects::share(word);
            }
        }
        memory::write(arrays::place(self.array, end + position), 0, word);
    }

    /// The array with the places at its end. It takes the reference to the array that it was before.
    #[must_use]
    pub fn done(self) -> u64 {
        let length = arrays::length(self.array) + self.count;
        if self.is_ours {
            memory::write(self.array, LENGTH, length);
            return self.array;
        }
        objects::retain(self.whole);
        let part = part(self.whole, arrays::elements(self.array), length);
        objects::release(self.array);
        part
    }
}

/// Tells the whole of a wide part that it is freed, if it was the last one.
fn wide_part_is_gone(array: u64) {
    let whole = memory::read(array, WHOLE);
    let shape = arrays::shape(whole);
    if shape & GROWN == 0 || objects::count(whole) == STATIC {
        return;
    }
    let places = memory::atomic_word(arrays::taken_place_wide(whole), 0);
    let mut now = places.load(Ordering::Acquire);
    loop {
        let taken = now % ONE_PART;
        let is_last = now / ONE_PART == 1 && taken != 0 && taken & EMPTYING == 0;
        let left = now - ONE_PART + if is_last { EMPTYING } else { 0 };
        match places.compare_exchange(now, left, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) if is_last => {
                places.fetch_sub(taken | EMPTYING, Ordering::Release);
                if objects::count(whole) > 0 {
                    memory::write(whole, SHAPE, arrays::shape(whole) & !TAKEN);
                }
                return;
            }
            Ok(_) => return,
            Err(other) => now = other,
        }
    }
}

impl Behind {
    /// Takes `count` places behind an array of two-word numbers, which others may have too.
    #[must_use]
    pub fn of_wide(array: u64, count: u64) -> Option<Behind> {
        let whole = arrays::whole_of(array);
        let shape = arrays::shape(whole);
        let fits = shape & (0xff | WIDE | GROWN | SECRET) == Kind::Numbers.code() | WIDE | GROWN;
        let whole_count = objects::count(whole);
        if !fits || whole_count == STATIC {
            return None;
        }
        let end = arrays::start_in_wide(whole, array) + arrays::length(array);
        let taken = end.checked_sub(arrays::length(whole))?;
        if end + count > shape >> 32 {
            return None;
        }
        let places = memory::atomic_word(arrays::taken_place_wide_with(whole, shape), 0);
        let before = places.load(Ordering::Relaxed);
        if before % ONE_PART != taken {
            return None;
        }
        let is_ours = whole != array && objects::is_only(array);
        let new = before + count + if is_ours { 0 } else { ONE_PART };
        let shared = whole_count < 0;
        if shared {
            memory::atomic_word(whole, SHAPE).fetch_or(TAKEN, Ordering::Relaxed);
            let (yes, no) = (Ordering::AcqRel, Ordering::Relaxed);
            places.compare_exchange(before, new, yes, no).ok()?;
        } else {
            memory::write(whole, SHAPE, shape | TAKEN);
            places.store(new, Ordering::Relaxed);
        }
        Some(Behind {
            array,
            whole,
            count,
            is_ours,
            objects: false,
            shared,
        })
    }

    /// Puts two words of an element into one of the places, counted from zero.
    pub fn set_wide(&mut self, position: u64, first: u64, second: u64) {
        let end = arrays::length(self.array);
        let place = arrays::place_wide(self.array, end + position);
        memory::write(place, 0, first);
        memory::write(place, 8, second);
    }

    /// The wide part with the places at its end.
    #[must_use]
    pub fn done_wide(self) -> u64 {
        let length = arrays::length(self.array) + self.count;
        if self.is_ours {
            memory::write(self.array, LENGTH, length);
            return self.array;
        }
        objects::retain(self.whole);
        let part = objects::allocate(PART_BYTES);
        let kind = arrays::kind(self.whole);
        header::write_plain_header(part, kind, 1);
        memory::write(
            part,
            SHAPE,
            arrays::shape(self.whole) & (0xff | WIDE) | PART,
        );
        memory::write(part, LENGTH, length);
        memory::write(part, ELEMENTS, arrays::elements(self.array));
        memory::write(part, WHOLE, self.whole);
        objects::release(self.array);
        part
    }
}

/// Whether something in elements is closed when its last owner is gone, by the word that says what they are.
#[must_use]
pub fn can_close(holds: u64) -> bool {
    holds & CLOSES != 0
}

/// A new part, which takes the reference to the whole.
fn part(whole: u64, first: u64, length: u64) -> u64 {
    let part = objects::allocate(PART_BYTES);
    let kind = arrays::kind(whole);
    header::write_plain_header(part, kind, 1);
    memory::write(part, SHAPE, arrays::shape(whole) & (0xff | WIDE) | PART);
    memory::write(part, LENGTH, length);
    memory::write(part, ELEMENTS, first);
    memory::write(part, WHOLE, whole);
    part
}

/// The elements of an array from `from` on, `count` of them, as a part of it. `None` if a copy is better: if the part
/// would keep more than four times its own size alive, if something in the elements can be closed (`holds`), or for a
/// secret. It takes no reference.
#[must_use]
pub fn some_of(array: u64, from: u64, count: u64, holds: u64) -> Option<u64> {
    let whole = arrays::whole_of(array);
    let shape = arrays::shape(whole);
    let is_large = count != 0 && count.saturating_mul(SHARE) >= shape >> 32;
    if !is_large || can_close(holds) || shape & SECRET != 0 {
        return None;
    }
    if shape & 0xff == Kind::Objects.code() {
        base::check_closes_nothing(arrays::element(array, from));
    }
    one_more(whole);
    objects::retain(whole);
    Some(part(whole, arrays::place(array, from), count))
}

/// Makes a part that only the caller has begin later and end earlier. It is `None` as for [`some_of`], or for an array
/// that is no such part. It takes the reference to the array only if there is a result.
///
/// This changes `ELEMENTS` of an array that only the caller has (decision 0121). Compiled code
/// therefore reads `ELEMENTS` again after a call that can change an array, and only marks it
/// read-only for static arrays.
#[must_use]
pub fn less_of(array: u64, from: u64, count: u64) -> Option<u64> {
    if arrays::shape(array) & PART == 0 || !objects::is_only(array) {
        return None;
    }
    let room = arrays::shape(memory::read(array, WHOLE)) >> 32;
    if count == 0 || count.saturating_mul(SHARE) < room {
        return None;
    }
    memory::write(array, ELEMENTS, arrays::place(array, from));
    memory::write(array, LENGTH, count);
    Some(array)
}

/// A part has at least this share of the room of the whole, as one out of so many.
const SHARE: u64 = 4;

/// Counts a new part. Only a whole that has grown needs to know: nobody can take places behind another one.
fn one_more(whole: u64) {
    if arrays::shape(whole) & GROWN == 0 || objects::count(whole) == STATIC {
        return;
    }
    let places = memory::atomic_word(arrays::taken_place(whole), 0);
    if objects::count(whole) < 0 {
        places.fetch_add(ONE_PART, Ordering::Relaxed);
    } else {
        places.store(places.load(Ordering::Relaxed) + ONE_PART, Ordering::Relaxed);
    }
}

/// Tells the whole that a part is freed, if the array is one. If it was the last part, this gives the objects that others
/// put behind the elements of the whole: nobody can reach them any more.
pub(super) fn part_is_gone(array: u64, each: impl FnMut(u64)) {
    if arrays::shape(array) & PART == 0 {
        return;
    }
    if arrays::shape(array) & WIDE != 0 {
        wide_part_is_gone(array);
        return;
    }
    let whole = memory::read(array, WHOLE);
    if arrays::shape(whole) & GROWN == 0 || objects::count(whole) == STATIC {
        return;
    }
    let places = memory::atomic_word(arrays::taken_place(whole), 0);
    let mut now = places.load(Ordering::Acquire);
    loop {
        let taken = now % ONE_PART;
        let is_last = now / ONE_PART == 1 && taken != 0 && taken & EMPTYING == 0;
        let left = now - ONE_PART + if is_last { EMPTYING } else { 0 };
        match places.compare_exchange(now, left, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) if is_last => return empty(whole, taken, each),
            Ok(_) => return,
            Err(other) => now = other,
        }
    }
}

/// Gives the objects in the places behind the elements of a whole that has no part, and then makes the places free.
///
/// Another task that has the whole can make a new part of it meanwhile. That one ends before these places, and as long as
/// they are not free, nobody gets one of them.
fn empty(whole: u64, taken: u64, mut each: impl FnMut(u64)) {
    if arrays::shape(whole) & 0xff == Kind::Objects.code() {
        let start = arrays::length(whole);
        for position in start..start + taken {
            each(memory::read(arrays::own_elements(whole) + position * 8, 0));
        }
    }
    let places = memory::atomic_word(arrays::taken_place(whole), 0);
    places.fetch_sub(taken | EMPTYING, Ordering::Release);
    if objects::count(whole) > 0 {
        memory::write(whole, SHAPE, arrays::shape(whole) & !TAKEN);
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use asterion_abi::Kind;

    use super::{Behind, CLOSES, less_of, one_more, part_is_gone, some_of};
    use crate::memory;
    use crate::objects::{
        Own, count, each_held, element, hidden, length, make_static, new_array, release, retain,
        share,
    };

    /// An array of the numbers from 0, with free room.
    fn roomy(length: u64, room: u64) -> u64 {
        let mut own = Own::with_room(room, length, Kind::Numbers);
        for position in 0..length {
            own.set(position, position);
        }
        own.done()
    }

    /// An array of the numbers from 0 that never grew.
    fn numbers(length: u64) -> u64 {
        let mut own = Own::new(length, Kind::Numbers);
        for position in 0..length {
            own.set(position, position);
        }
        own.done()
    }

    fn all(array: u64) -> Vec<u64> {
        (0..length(array)).map(|at| element(array, at)).collect()
    }

    /// A push to an array that others have, which takes its reference.
    fn pushed(array: u64, number: u64) -> Option<u64> {
        let mut behind = Behind::of(array, 1, Kind::Numbers, 0)?;
        behind.set(0, number);
        Some(behind.done())
    }

    // [EXP-07]
    #[test]
    fn the_first_one_who_pushes_gets_the_place_and_nobody_else_sees_it() {
        let old = roomy(2, 4);
        retain(old);
        retain(old);
        let longer = pushed(old, 7).unwrap();
        assert_eq!((all(old), all(longer)), (vec![0, 1], vec![0, 1, 7]));
        assert!(pushed(old, 8).is_none());
        // The longer one is alone, but not its elements.
        assert!(Own::of(longer).is_none());
        let longest = pushed(longer, 9).unwrap();
        assert_eq!((longest, all(longest)), (longer, vec![0, 1, 7, 9]));
        retain(longest);
        assert!(pushed(longest, 10).is_none(), "there is no more room");
        for array in [old, old, longest, longest] {
            release(array);
        }
    }

    // [EXP-07]
    #[test]
    fn who_is_left_alone_may_write_and_has_the_room_again() {
        let old = roomy(1, 3);
        retain(old);
        let longer = pushed(old, 7).unwrap();
        release(old);
        let mut own = Own::of(longer).unwrap();
        assert_eq!(own.room(), 3);
        own.set(0, 5);
        own.set_length(1);
        let shorter = own.done();
        retain(shorter);
        let again = pushed(shorter, 6).unwrap();
        assert_eq!((all(shorter), all(again)), (vec![5], vec![5, 6]));
        release(again);
        release(shorter);
        // The other way round: the part goes first, and the next one gets the place again.
        let old = roomy(1, 3);
        for number in 7..9 {
            retain(old);
            let longer = pushed(old, number).unwrap();
            assert_eq!(all(longer), [0, number]);
            release(longer);
        }
        let own = Own::at_once(old).unwrap();
        assert_eq!(length(own.array()), 1);
        release(own.done());
    }

    // [EXP-07], [ARC-14]
    #[test]
    fn objects_behind_an_array_live_as_long_as_a_part_that_can_have_them() {
        let items = [(); 3].map(|()| new_array(0, Kind::Numbers));
        let counts = || items.map(count);
        for item in items {
            retain(item);
        }
        let mut own = Own::with_room(4, 1, Kind::Objects);
        own.set(0, items[0]);
        let old = own.done();
        let longer = |array: u64, item: u64| {
            let mut behind = Behind::of(array, 1, Kind::Objects, 1).unwrap();
            behind.set(0, item);
            behind.done()
        };
        retain(old);
        let two = longer(old, items[1]);
        retain(two);
        let three = longer(two, items[2]);
        let mut held = Vec::new();
        each_held(three, |object| held.push(object));
        assert_eq!(held, [old]);
        // The whole does not know which part had it.
        release(three);
        assert_eq!(counts(), [2, 2, 2]);
        release(two);
        assert_eq!(counts(), [2, 1, 1]);
        release(old);
        assert_eq!(counts(), [1, 1, 1]);
        for item in items {
            release(item);
        }
    }

    /// An array of one object, and one of two that shares it, with the second object.
    fn two_with_objects() -> (u64, u64, u64) {
        let item = new_array(0, Kind::Numbers);
        let mut own = Own::with_room(3, 1, Kind::Objects);
        own.set(0, new_array(0, Kind::Numbers));
        let old = own.done();
        retain(old);
        let mut behind = Behind::of(old, 1, Kind::Objects, 1).unwrap();
        behind.set(0, item);
        (old, behind.done(), item)
    }

    /// An array never grew if it was made with as many elements as it has. It has no word that counts its parts, so nothing
    /// may look for one behind it.
    // [EXP-07], [TYP-60]
    #[test]
    fn an_array_that_never_grew_can_have_parts() {
        let items = [(); 4].map(|()| new_array(0, Kind::Numbers));
        let mut own = Own::new(4, Kind::Objects);
        for (position, item) in (0..).zip(items) {
            own.set(position, item);
        }
        let old = own.done();
        let rest = some_of(old, 1, 3, 1).unwrap();
        assert_eq!((count(old), all(rest)), (2, items[1..].to_vec()));
        let last = some_of(rest, 2, 1, 1).unwrap();
        // It refers to the array with the elements and not to the other part.
        assert_eq!((count(old), count(rest), all(last)), (3, 1, vec![items[3]]));
        assert!(Behind::of(last, 1, Kind::Objects, 1).is_none());
        release(old);
        release(rest);
        // The last one keeps all of them, and may write when it is alone.
        assert_eq!(items.map(count), [1; 4]);
        let own = Own::of(last).unwrap();
        assert_eq!((own.room(), length(own.array())), (1, 1));
        release(own.done());
    }

    // [TYP-60]
    #[test]
    fn a_part_keeps_at_most_four_times_its_size() {
        let exact = numbers(8);
        let part = some_of(exact, 6, 2, 0).unwrap();
        assert_eq!(all(part), [6, 7]);
        assert!(some_of(exact, 7, 1, 0).is_none());
        assert!(some_of(exact, 3, 0, 0).is_none());
        // The room that nobody uses is kept alive as well.
        let open = roomy(8, 12);
        assert!(some_of(open, 0, 2, 0).is_none());
        let third = some_of(open, 0, 3, 0).unwrap();
        for array in [part, exact, third, open] {
            release(array);
        }
    }

    // [EXP-07], [TYP-60]
    #[test]
    fn a_part_that_only_the_caller_has_moves_on_itself() {
        let old = roomy(8, 9);
        let rest = some_of(old, 1, 7, 0).unwrap();
        assert_eq!(less_of(rest, 1, 6), Some(rest));
        assert_eq!(all(rest), [2, 3, 4, 5, 6, 7]);
        // The free place is still behind it.
        let longer = pushed(rest, 9).unwrap();
        assert_eq!((longer, all(longer)), (rest, vec![2, 3, 4, 5, 6, 7, 9]));
        // Somebody else has it, or it would be too small, or it has its elements itself.
        retain(rest);
        assert!(less_of(rest, 1, 6).is_none());
        release(rest);
        assert!(less_of(rest, 0, 2).is_none());
        assert!(less_of(old, 0, 4).is_none());
        release(old);
        let mut own = Own::of(rest).unwrap();
        assert_eq!(own.room(), 7);
        own.set(0, 5);
        release(own.done());
    }

    // [PRG-13], [PRG-36]
    #[test]
    fn nobody_has_a_part_of_what_is_closed_or_of_a_secret() {
        let old = numbers(4);
        assert!(some_of(old, 0, 3, CLOSES).is_none());
        let secret = hidden(old);
        assert!(some_of(secret, 0, 3, 0).is_none());
        release(secret);
        release(old);
    }

    // [EFF-32]
    #[test]
    fn whoever_shares_an_array_shares_what_is_behind_it() {
        let (old, longer, item) = two_with_objects();
        share(longer);
        assert_eq!((count(longer), count(old), count(item)), (-1, -2, -1));
        release(longer);
        release(old);
    }

    // [EXP-07], [ARC-14]
    #[test]
    fn a_part_that_is_left_alone_lets_go_of_what_is_behind_it() {
        let (old, longer, _) = two_with_objects();
        let last = new_array(0, Kind::Numbers);
        retain(last);
        retain(longer);
        let mut behind = Behind::of(longer, 1, Kind::Objects, 1).unwrap();
        behind.set(0, last);
        release(behind.done());
        release(old);
        assert_eq!(count(last), 2);
        let own = Own::of(longer).unwrap();
        assert_eq!((count(last), own.room()), (1, 3));
        release(own.done());
        release(last);
    }

    // [EXP-07]
    #[test]
    fn a_part_that_got_longer_twice_gives_all_places_back() {
        let old = roomy(1, 3);
        retain(old);
        let longer = pushed(pushed(old, 5).unwrap(), 6).unwrap();
        assert_eq!(all(longer), [0, 5, 6]);
        release(longer);
        let own = Own::at_once(old).unwrap();
        release(own.done());
    }

    // [EFF-32]
    #[test]
    fn an_object_that_goes_behind_a_shared_array_is_shared_too() {
        let item = new_array(0, Kind::Numbers);
        let old = Own::with_room(1, 0, Kind::Objects).done();
        share(old);
        retain(old);
        let mut behind = Behind::of(old, 1, Kind::Objects, 1).unwrap();
        behind.set(0, item);
        let longer = behind.done();
        // Another task can let go of the array last, and of this with it.
        assert_eq!(count(item), -1);
        release(longer);
        release(old);
    }

    // [EXP-07], [PRG-13]
    #[test]
    fn nobody_shares_the_room_of_what_is_closed_or_exact() {
        let old = roomy(1, 3);
        retain(old);
        assert!(Behind::of(old, 1, Kind::Numbers, CLOSES).is_none());
        assert!(Behind::of(old, 1, Kind::Objects, 1).is_none());
        assert!(Behind::of(old, 3, Kind::Numbers, 0).is_none());
        release(old);
        release(old);
        let exact = new_array(0, Kind::Numbers);
        retain(exact);
        assert!(Behind::of(exact, 1, Kind::Numbers, 0).is_none());
        release(exact);
        release(exact);
    }

    // [EXP-07]
    #[test]
    fn nobody_shares_the_room_of_a_static_array() {
        let old = roomy(1, 3);
        make_static(old);
        assert!(Behind::of(old, 1, Kind::Numbers, 0).is_none());
        // Nobody else frees it.
        memory::write_count(old, 1);
        release(old);
    }

    /// The number of rounds of a test with several tasks. Miri runs few, each time with another order of the threads.
    const ROUNDS: u64 = if cfg!(miri) { 3 } else { 2000 };
    const TASKS: u64 = 4;

    /// An array of one object with room for two more, which tasks share, and of which each has a reference.
    fn shared_by_tasks() -> u64 {
        let mut own = Own::with_room(3, 1, Kind::Objects);
        own.set(0, new_array(0, Kind::Numbers));
        let old = own.done();
        share(old);
        for _ in 0..TASKS {
            retain(old);
        }
        old
    }

    /// Pushes an array with the number of a task, and takes the reference to the old array.
    fn pushed_by(task: u64, old: u64) -> Option<u64> {
        let mut mine = Own::new(1, Kind::Numbers);
        mine.set(0, task);
        let mine = mine.done();
        let Some(mut behind) = Behind::of(old, 1, Kind::Objects, 1) else {
            release(mine);
            release(old);
            return None;
        };
        behind.set(0, mine);
        let longer = behind.done();
        // It is what this task put there, also while the others look for the same place.
        assert_eq!(length(longer), 2);
        assert_eq!(all(element(longer, 1)), [task]);
        Some(longer)
    }

    // [EXP-07], [EFF-32]
    #[test]
    fn exactly_one_of_several_tasks_gets_the_place_behind_an_array() {
        for round in 0..ROUNDS {
            let old = shared_by_tasks();
            let longer: Vec<u64> = thread::scope(|scope| {
                let tasks = [0, 1, 2, 3].map(|task| scope.spawn(move || pushed_by(task, old)));
                let longer = tasks.into_iter().map(|task| task.join().unwrap());
                longer.flatten().collect()
            });
            assert_eq!(longer.len(), 1, "round {round}");
            assert_eq!(length(old), 1);
            release(longer[0]);
            assert_eq!(count(old), -1);
            release(old);
        }
    }

    /// Pushes and lets go of the result, a few times, and then lets go of the old array.
    fn push_often(task: u64, old: u64) {
        for _ in 0..3 {
            retain(old);
            if let Some(longer) = pushed_by(task, old) {
                release(longer);
            }
        }
        release(old);
    }

    // [EXP-07], [EFF-32]
    #[test]
    fn tasks_get_a_place_again_that_another_one_let_go_of() {
        for _ in 0..ROUNDS {
            let old = shared_by_tasks();
            thread::scope(|scope| {
                for task in 0..TASKS {
                    scope.spawn(move || push_often(task, old));
                }
            });
            // Nobody is left, and nothing behind the array.
            let own = Own::of(old).unwrap();
            assert_eq!((length(own.array()), own.room()), (1, 3));
            let old = own.done();
            let longer = pushed_by(9, old).unwrap();
            assert_eq!(length(longer), 2);
            release(longer);
        }
    }

    /// Makes a part of an array that tasks share, reads it, and lets go of it, a few times. Then it lets go of the array.
    fn part_often(old: u64) {
        for _ in 0..3 {
            let part = some_of(old, 0, 1, 1).unwrap();
            assert_eq!((length(part), length(element(part, 0))), (1, 0));
            release(part);
        }
        release(old);
    }

    /// Half of the tasks put something behind the array and let go of it, and the others make parts of it meanwhile.
    // [EXP-07], [EFF-32]
    #[test]
    fn a_new_part_can_be_made_while_the_last_one_goes() {
        for _ in 0..ROUNDS {
            let old = shared_by_tasks();
            thread::scope(|scope| {
                for task in 0..TASKS / 2 {
                    scope.spawn(move || push_often(task, old));
                    scope.spawn(move || part_often(old));
                }
            });
            let own = Own::of(old).unwrap();
            assert_eq!((length(own.array()), own.room()), (1, 3));
            let longer = pushed_by(9, own.done()).unwrap();
            release(longer);
        }
    }

    /// What was pushed is let go of once, also if a part comes and goes while that happens, and nobody gets the places
    /// before the end.
    // [EXP-07], [EFF-32]
    #[test]
    fn a_part_that_comes_and_goes_meanwhile_lets_go_of_nothing() {
        let old = shared_by_tasks();
        let longer = pushed_by(7, old).unwrap();
        let mut gone = 0;
        part_is_gone(longer, |pushed| {
            gone += 1;
            assert!(Behind::of(old, 1, Kind::Objects, 1).is_none());
            release(some_of(old, 0, 1, 1).unwrap());
            release(pushed);
        });
        assert_eq!(gone, 1);
        // The part is there again for the others, and the places are free.
        one_more(old);
        retain(old);
        release(pushed_by(8, old).unwrap());
        release(longer);
        for _ in 0..TASKS {
            release(old);
        }
    }

    /// The part and the array with the elements go at the same time, and nobody else has either.
    // [EXP-07], [EFF-32], [ARC-14]
    #[test]
    fn the_last_two_owners_can_let_go_at_the_same_time() {
        for _ in 0..ROUNDS {
            let mut own = Own::with_room(3, 1, Kind::Objects);
            own.set(0, new_array(0, Kind::Numbers));
            let old = own.done();
            share(old);
            retain(old);
            let longer = pushed_by(7, old).unwrap();
            thread::scope(|scope| {
                scope.spawn(move || release(longer));
                scope.spawn(move || release(old));
            });
        }
    }
}
