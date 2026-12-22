//! A member of a group: it reads the partitions that the group gives it, gives their messages to
//! the program, and tells the servers which of them are done.
//!
//! A member has a thread of its own, on which `librdkafka` calls it back when partitions come and
//! go, and which may wait there. The messages of each partition wait in a queue of `librdkafka`,
//! which asks the servers for more when few are left. The program takes them from there without
//! waiting, and hears from the threads of `librdkafka` when a queue has some again. `librdkafka`
//! tells the servers how far each partition is done, but only what `done` noted.

mod lines;
mod membership;
mod queue;
mod shared;
mod watcher;

pub(crate) use lines::Partition;
pub(crate) use membership::Member;
