//! `asterion build`, and `asterion dev`, which builds again after each change.

pub(crate) mod app;
mod command;
pub(crate) mod dev;
mod dist;
pub(crate) mod foreign;
pub(crate) mod image;
pub(crate) mod native;
pub(crate) mod packed;
mod page;
pub(crate) mod record;
pub(crate) mod starts;
pub(crate) mod target;

pub(crate) use command::run;
