//! Names with dots: paths, and the names of fields with nothing before their dot.

mod effects;
mod named;
mod written;

pub(crate) use written::{Callee, Segment, is_upper};
