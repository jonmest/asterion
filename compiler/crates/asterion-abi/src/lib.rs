//! What compiled programs and the runtime library agree on: how values look in memory, how a
//! compiled program is stored in the executable, and which functions the runtime library offers.
//! The native code generator and the runtime library both use this crate, so that the two sides
//! cannot disagree.

mod calls;
mod effect_functions;
#[macro_use]
mod functions;
mod image;
mod layout;
mod machine;
mod places;
mod signals;
mod table;

pub use calls::{Call, CallPlace, Calls, write_calls};
pub use image::{HEADER_SIZE, Header, IMAGE_MAGIC, TRAILER_MAGIC, TRAILER_SIZE, Trailer};
pub use layout::{
    COUNT, FIELDS, HANDLERS, Kind, LENGTH, MASK, MAX_FIELDS, NumberType, SHAPE, STATIC,
    SYSTEM_ASYNC, Shape, WORD,
};
pub use machine::Machine;
pub use places::PlaceStep;
pub use signals::{FAILED, FIBER_MARK, PANICKED, TOKEN_MARK};
pub use table::{FINGERPRINT, Returns, RuntimeFunction, StartMark};
