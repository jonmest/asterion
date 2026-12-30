//! What the dependencies of a program do in it: `asterion audit`, and the check that `asterion.toml`
//! allows it (PKG-11, PKG-12).

mod command;
mod lines;
mod needs;

pub(crate) use command::{files, run};
pub(crate) use lines::{Line, lines, problems};
pub(crate) use needs::{Need, needs};
