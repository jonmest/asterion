//! Failures (section 5 of the effects chapter).

mod ahead;
mod errors;
mod nested;
mod results;
mod settled;
mod several;
pub(crate) mod streams;

pub(crate) use nested::Nested;
