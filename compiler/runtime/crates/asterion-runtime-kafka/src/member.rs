//! A member of a group: it reads the partitions that the group gives it, gives their messages to
//! the program, and tells the servers which of them are done.
//!
//! A member has a thread of its own, on which it hears from `librdkafka` when partitions come and
//! go, and tells the servers how far each partition is done. The messages of each partition wait in
//! a queue of `librdkafka`, which asks the servers for more when few are left. The program takes
//! them from there without waiting, and hears from the threads of `librdkafka` when a queue has
//! some again.

mod batch;
mod counted;
mod lines;
mod membership;
mod moves;
mod news;
mod notes;
mod queue;
mod shared;
mod stalls;
mod starts;
mod watcher;

pub(crate) use lines::Partition;
pub(crate) use membership::Member;
pub(crate) use moves::HAND_OVER;
pub(crate) use notes::Done;
pub(crate) use queue::is_damage;
