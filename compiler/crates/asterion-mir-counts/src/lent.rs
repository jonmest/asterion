//! What a function takes over from its caller, and which locals need no counts, because the caller keeps what they have until
//! the function ends (`Holds::Kept`).

pub(crate) mod rows;
pub(crate) mod takes;
pub(crate) mod walks;
