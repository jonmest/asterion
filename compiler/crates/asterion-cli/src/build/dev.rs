//! `asterion dev`: a small server for a page, which builds it again after each change (PKG-22).

mod command;
mod connections;
mod events;
mod files;
mod proxy;
mod request;
mod watch;

pub(crate) use command::{Options, run};
