//! The parts of arrays, and the free places behind an array that others have too (EXP-07, decision 0121).
//!
//! The word behind the last place of a grown whole says how many places were taken behind its own elements, and how many
//! parts it has. When the last part is gone, so is what is in these places, and they are free again. As long as there is
//! one, all of it stays, also what only another part had.

use std::sync::atomic::Ordering;

use asterion_abi::{COUNT, ELEMENTS, Kind, LENGTH, SHAPE, STATIC};

use crate::objects::arrays::{self, GROWN, ONE_PART, PART, SECRET, TAKEN, WHOLE};
use crate::objects::base;
use crate::{memory, objects};

/// The bit that says of elements that something in them is closed as soon as nobody has it any more, such as a file. It
/// is that of the first type in a word about types, whose bit 0 says whether they are objects.
const CLOSES: u64 = 1 << asterion_abi::CLOSES;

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
        if !fits || can_close(holds) || objects::count(whole) == STATIC {
            return None;
        }
        let end = arrays::start_in(whole, array) + arrays::length(array);
        let taken = end.checked_sub(arrays::length(whole))?;
        if end + count > shape >> 32 {
            return None;
        }
        let places = memory::atomic_word(arrays::taken_place(whole), 0);
        // Tasks that share the whole can do this at the same time, and one of them gets the places. Whoever sees the
        // new number has nothing to do with what is in them: a part comes to others in another way.
        let before = places.load(Ordering::Relaxed);
        if before % ONE_PART != taken {
            return None;
        }
        let is_ours = whole != array && objects::is_only(array);
        let new = before + count + if is_ours { 0 } else { ONE_PART };
        if objects::count(whole) < 0 {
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
        })
    }

    /// Puts an element into one of the places, counted from zero. It takes the reference to an object.
    pub fn set(&mut self, position: u64, word: u64) {
        let end = arrays::length(self.array);
        if arrays::shape(self.whole) & 0xff == Kind::Objects.code() {
            base::check_closes_nothing(word);
            if objects::count(self.whole) < 0 {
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

/// Whether something in elements is closed when its last owner is gone, by the word that says what they are.
#[must_use]
pub fn can_close(holds: u64) -> bool {
    holds & CLOSES != 0
}

/// A new part, which takes the reference to the whole.
fn part(whole: u64, first: u64, length: u64) -> u64 {
    let part = objects::allocate(PART_BYTES);
    memory::write(part, COUNT, 1);
    memory::write(part, SHAPE, arrays::shape(whole) & 0xff | PART);
    memory::write(part, LENGTH, length);
    memory::write(part, ELEMENTS, first);
    memory::write(part, WHOLE, whole);
    part
}

/// Tells the whole that a part is freed, if the array is one. If it was the last part, this gives the objects that others
/// put behind the elements of the whole: nobody can reach them any more.
pub(super) fn part_is_gone(array: u64, mut each: impl FnMut(u64)) {
    if arrays::shape(array) & PART == 0 {
        return;
    }
    let whole = memory::read(array, WHOLE);
    let places = memory::atomic_word(arrays::taken_place(whole), 0);
    let mut now = places.load(Ordering::Acquire);
    while now / ONE_PART != 1 || now % ONE_PART == 0 {
        let (yes, no) = (Ordering::AcqRel, Ordering::Acquire);
        match places.compare_exchange(now, now - ONE_PART, yes, no) {
            Ok(_) => return,
            Err(other) => now = other,
        }
    }
    // The last part, and somebody took places. Only a part ends where these do, so no other task changes the word before
    // it is 0. After that, the places can have something else in them.
    if arrays::shape(whole) & 0xff == Kind::Objects.code() {
        let start = arrays::length(whole);
        for position in start..start + now % ONE_PART {
            each(memory::read(arrays::own_elements(whole) + position * 8, 0));
        }
    }
    places.store(0, Ordering::Release);
    if objects::count(whole) > 0 {
        memory::write(whole, SHAPE, arrays::shape(whole) & !TAKEN);
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use asterion_abi::{COUNT, Kind};

    use super::{Behind, CLOSES};
    use crate::memory;
    use crate::objects::{
        Own, count, each_held, element, length, make_static, new_array, release, retain, share,
    };

    /// An array of the numbers from 0, with free room.
    fn roomy(length: u64, room: u64) -> u64 {
        let mut own = Own::with_room(room, length, Kind::Numbers);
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
        memory::write(old, COUNT, 1);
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
}
