//! `asterion build --image`: the container image of a native program (PKG-31), written without
//! Docker and without root (decision 0038).

mod command;
mod commit;
mod content;
mod layout;
mod name;
pub(crate) mod settings;
mod tar;

pub(crate) use command::{build, build_app};
