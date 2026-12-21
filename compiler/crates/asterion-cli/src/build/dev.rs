//! `asterion dev`: a small server for a page, which builds it again after each change (PKG-22), and
//! the service of an app with it (PKG-30).

mod builds;
mod command;
mod connections;
mod events;
mod files;
mod proxy;
mod request;
mod watch;

pub(crate) use command::{Options, command, run};
