//! `asterion dev`: a native program that starts again after each change (CMD-08), or a small server for
//! a page, which builds it again (PKG-22), and the service of an app with it (PKG-30).

mod builds;
mod command;
mod connections;
mod events;
mod files;
mod program;
mod proxy;
mod request;

pub(crate) use command::{Options, command, run};
