//! What the native target has of `std/http`: the request that a task of a web server answers
//! (PRG-19), and the bytes that a reader of a stream gives back (PRG-24).

mod bytes;
mod kept;
mod requests;

pub(crate) use bytes::{array, to_vec};
pub(crate) use kept::{keep, kept};
pub(crate) use requests::{answering, asked, call_handler};
