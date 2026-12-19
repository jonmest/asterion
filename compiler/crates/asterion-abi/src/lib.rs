//! What compiled programs and the runtime library agree on: how values look in memory, how a
//! compiled program is stored in the executable, and which functions the runtime library offers.
//! The native code generator and the runtime library both use this crate, so that the two sides
//! cannot disagree.

mod functions;
mod image;
mod layout;

pub use functions::{Returns, RuntimeFunction};
pub use image::{Header, Trailer, HEADER_SIZE, IMAGE_MAGIC, PAGE, TRAILER_MAGIC, TRAILER_SIZE};
pub use layout::{
    Kind, NumberType, Shape, COUNT, FIELDS, LENGTH, MASK, MAX_FIELDS, SHAPE, STATIC, WORD,
};
