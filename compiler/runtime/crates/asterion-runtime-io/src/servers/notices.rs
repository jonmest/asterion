//! What servers and clients have to say, on its way to the log of the program (PRG-299).

mod queue;
mod values;

pub use queue::{Named, Notice, Notices, begin, end, forget, next, next_now, of, say};
pub use values::Part;
