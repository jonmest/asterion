//! `asterion update`, which moves the packages from Git to other commits, after it compared what
//! they promise (PKG-15, PKG-17).

mod allowed;
mod arguments;
mod command;
mod manifests;

pub(crate) use arguments::Wanted;
pub(crate) use command::{run, sharing_problem};
