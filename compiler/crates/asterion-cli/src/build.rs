//! `asterion build`, and `asterion dev`, which builds again after each change.

mod command;
pub(crate) mod dev;
pub(crate) mod native;
mod page;
pub(crate) mod record;

pub(crate) use command::run;
