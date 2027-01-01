//! What compiled programs and the runtime library agree on: how values look in memory, how a
//! compiled program is stored in the executable, and which functions the runtime library offers.
//! The native code generator and the runtime library both use this crate, so that the two sides
//! cannot disagree.

#[macro_use]
mod functions;
mod generated;
mod image;
mod layout;
mod lines;
mod machine;
mod natives;
mod places;
mod signals;
mod table;
mod variants;

pub use image::{HEADER_SIZE, Header, IMAGE_MAGIC, TRAILER_MAGIC, TRAILER_SIZE, Trailer};
pub use layout::{
    ARRAY_GROWN, ARRAY_LOCKED, ARRAY_PART, ARRAY_SECRET, ARRAY_TAKEN, ARRAY_WIDE, CLOSES, COUNT,
    ELEMENTS, FIELDS, GREATER, HANDLERS, Kind, LAST_ORDER_TAG, LENGTH, MAP_FIELDS, MASK, MASKED,
    NumberType, ORD_COMPARE, ORD_HASH, ORDER_ITSELF, ORDER_OF_ARRAY, ORDER_OF_FLAT, ORDER_OF_FLAT2,
    ORDER_OF_PARTS, ORDER_OF_VARIANTS, OWN_ELEMENTS, Order, SHAPE, STATIC, SYSTEM_ASYNC, Shape,
    WALK_COUNT, WALK_LEFT, WALK_START, WITH_ORDER, WORD, mask_offset, words_of,
};
pub use lines::{Line, Lines, Place, write_lines};
pub use machine::{Machine, RESULT_WORDS, X64_NEEDS};
pub use natives::{LibraryType, Native};
pub use places::PlaceStep;
pub use signals::{FAILED, FIBER_MARK, PANICKED, RESTS_MARK, TOKEN_MARK};
pub use table::{FINGERPRINT, First, Returns, Runs, RuntimeFunction, StartMark};
pub use variants::{is_variant, variant};
