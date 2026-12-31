//! The lowest layer of the runtime library of the native target: the memory of objects. It turns
//! the addresses that compiled code hands over into pointers, makes objects, counts their
//! references, and frees them, and it keeps the blocks that threads free for the next objects and
//! for the Rust code. What it has to call above itself it calls through `upward`.

mod checks;
pub mod dumps;
pub mod entries;
mod left;
pub mod memory;
pub mod objects;
pub mod once;
pub mod pair;
pub mod reuse;
mod room;
pub mod samples;
pub mod upward;
