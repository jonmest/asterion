//! Files that are generated from others (GRD-08).

mod command;
mod library;
mod proto;
mod rules;
mod shapes;

pub(crate) use command::{check, write};
