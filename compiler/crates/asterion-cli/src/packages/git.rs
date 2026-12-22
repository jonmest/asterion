//! Git repositories that packages come from: their commits, and the Git tags of their releases.

mod commits;
mod own;
mod state;
mod tags;

pub(crate) use commits::{GitError, checkout};
pub(crate) use own::Own;
pub(crate) use tags::{Release, Tag, releases, tag_name, tags};
