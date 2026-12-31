//! The values of the runtime library that tasks own: tasks, scopes, locks, channels, publishers, and
//! turns, as objects of the kind `Native` that hold their number, and what is let go of when such
//! an object is freed.

use std::sync::Arc;

use asterion_abi::{
    COUNT, FAILED, FIBER_MARK, Kind, MASK, PANICKED, RESTS_MARK, SHAPE, Shape, TOKEN_MARK,
};
use asterion_runtime_fibers::fibers::{self, Results};
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;
use asterion_runtime_values::values;

use super::cells::Cell;
use super::{Id, with};
use super::{channels, locks, publishers, scopes};

/// What a value of the runtime library is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Native {
    Task,
    Scope,
    Lock,
    Channel,
    Publisher,
    Turn,
}

impl Native {
    const ALL: [Native; 6] = [
        Native::Task,
        Native::Scope,
        Native::Lock,
        Native::Channel,
        Native::Publisher,
        Native::Turn,
    ];

    pub(super) fn code(self) -> u64 {
        match self {
            Native::Task => 1,
            Native::Scope => 2,
            Native::Lock => 3,
            Native::Channel => 4,
            Native::Publisher => 5,
            Native::Turn => 6,
        }
    }
}

pub(super) fn shape(object: u64) -> Option<Shape> {
    Shape::from_word(memory::read(object, SHAPE))
}

/// Whether the value of a stop with the signal is an object: the text of a failure for the
/// handlers of the system, or what the mark in the place of a token, or the fiber of a `handle`,
/// says. The signal is not 0.
pub(super) fn stop_results(stop: Pair) -> Results {
    let signal = stop.status;
    if signal == FAILED {
        return Results::Objects;
    }
    // The message of a panic is text, but a panic further out has none (MOD-30).
    if signal == PANICKED {
        return if stop.value == 0 {
            Results::Numbers
        } else {
            Results::Objects
        };
    }
    let mark = memory::read(signal, 0);
    if mark == FIBER_MARK {
        fibers::results_of(signal)
    } else if mark == TOKEN_MARK | 1 || mark == RESTS_MARK | 1 {
        Results::Objects
    } else {
        Results::Numbers
    }
}

/// A new value of the runtime library.
pub(super) fn native(what: Native, id: Id) -> u64 {
    let object = objects::allocate(40);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 2,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), what.code());
    memory::write(object, objects::field_offset(1), id);
    object
}

/// A new value for a channel, which holds a reference to the channel itself.
pub(super) fn channel_object(channel: Arc<channels::Channel>) -> u64 {
    native_with(Native::Channel, channel.id, memory::arc_word(channel))
}

/// The same for a lock.
pub(super) fn lock_object(lock: Arc<locks::Lock>) -> u64 {
    native_with(Native::Lock, lock.id, memory::arc_word(lock))
}

/// A new value of the runtime library that holds `reference` as well.
fn native_with(what: Native, id: Id, reference: u64) -> u64 {
    let object = objects::allocate(48);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 3,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), what.code());
    memory::write(object, objects::field_offset(1), id);
    memory::write(object, objects::field_offset(2), reference);
    object
}

/// A new value for a task, which holds a reference to the task itself.
pub(super) fn task_object(task: Arc<Cell>) -> u64 {
    native_with(Native::Task, task.id, memory::arc_word(task))
}

/// The channel of a value for one, for as long as the caller has the value.
pub(super) fn channel_in<'object>(object: u64) -> &'object channels::Channel {
    id_of(object, Native::Channel);
    // The value holds a reference to the channel from `channel_object` until it is freed.
    memory::arc_value(objects::field(object, 2))
}

/// The channel of a value for one, with a reference of its own.
pub(super) fn channel_from(object: u64) -> Arc<channels::Channel> {
    id_of(object, Native::Channel);
    // As above.
    memory::arc_clone(objects::field(object, 2))
}

/// The task of a value for one, for as long as the caller has the value.
pub(super) fn task_in<'object>(object: u64) -> &'object Cell {
    id_of(object, Native::Task);
    // The value holds a reference to the task from `task_object` until it is freed.
    memory::arc_value(objects::field(object, 2))
}

/// The lock of a value for one, with a reference of its own.
pub(super) fn lock_from(object: u64) -> Arc<locks::Lock> {
    id_of(object, Native::Lock);
    // The value holds a reference to the lock from `lock_object` until it is freed.
    memory::arc_clone(objects::field(object, 2))
}

/// Takes back the reference that a value for a lock holds, when the value is freed.
fn lock_of(object: u64) -> Arc<locks::Lock> {
    // The value held this reference from `lock_object`, and is freed now.
    memory::arc_take(objects::field(object, 2))
}

/// Takes back the reference that a value for a task holds, when the value is freed.
fn task_of(object: u64) -> Arc<Cell> {
    // The value held this reference from `task_object`, and is freed now.
    memory::arc_take(objects::field(object, 2))
}

/// Takes back the reference that a value for a channel holds, when the value is freed.
fn channel_of(object: u64) -> Arc<channels::Channel> {
    // The value held this reference from `channel_object`, and is freed now.
    memory::arc_take(objects::field(object, 2))
}

/// The number of a value of the runtime library, which has to be of the kind.
pub(super) fn id_of(object: u64, what: Native) -> Id {
    if objects::field(object, 0) != what.code() {
        failure::panic("a value of the runtime library of another kind");
    }
    objects::field(object, 1)
}

/// Lets go of what a value of the runtime library holds, when its object is freed.
pub fn freed(object: u64) {
    let code = objects::field(object, 0);
    let id = objects::field(object, 1);
    let Some(what) = Native::ALL.into_iter().find(|what| what.code() == code) else {
        return;
    };
    match what {
        Native::Channel => drop(channel_of(object)),
        Native::Lock => drop(lock_of(object)),
        // A task and a scope have locks of their own.
        Native::Task => return scopes::let_go(&task_of(object)),
        Native::Scope => return,
        Native::Publisher | Native::Turn => {}
    }
    with(|world| match what {
        Native::Task | Native::Scope => {}
        Native::Lock => {
            world.locks.remove(&id);
        }
        Native::Channel => channels::let_go(world, id),
        Native::Publisher => publishers::let_go_publisher(world, id),
        Native::Turn => {
            world.turns.remove(&id);
        }
    });
}

/// An `Option`: `Some` with the value, or `None`.
pub(super) fn option(value: Option<u64>, results: Results) -> u64 {
    match value {
        Some(value) => values::fields(0, &[value], u64::from(results == Results::Objects)),
        None => values::fields(1, &[], 0),
    }
}

/// Whether a word from compiled code says that values are objects.
pub(super) fn results(objects: u64) -> Results {
    if objects == 0 {
        Results::Numbers
    } else {
        Results::Objects
    }
}
