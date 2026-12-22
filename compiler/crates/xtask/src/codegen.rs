//! Files that are generated from others (GRD-08).

mod command;
mod library;
mod proto;
mod rules;

pub(crate) use command::{check, write};
