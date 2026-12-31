//! Comparing values with the function that a program gives for it, without calling it where it is that of
//! numbers or texts (decision 0079).

mod bytes;
mod compares;
mod merge;

pub(crate) use compares::{
    Compares, Direction, Keyed, WithOrder, order_of_keys, with_keys, with_order,
};
