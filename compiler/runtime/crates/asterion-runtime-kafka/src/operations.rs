//! The operations of `KafkaClient` (PRG-31). Each takes and gives back objects of the program, and waits
//! as every operation of the system does.

mod answers;
mod clients;
mod members;
mod open;
mod readers;

pub use clients::{close, keep, open, trouble};
pub use members::{again, age, changes, done, finish, join, lag, leave, next, next_batch};
pub use readers::{close_reader, next_read, open_reader};
