//! Running a command again after each change (CMD-02), and what `asterion dev` shares with that:
//! finding out that files changed, and a program that ends when it is no longer wanted.

mod again;
mod files;
mod keeper;
mod kept;
mod passed;

pub(crate) use again::{Watching, flag};
pub(crate) use files::{Directly, Watched};
pub(crate) use keeper::{COMMAND, command, keep};
pub(crate) use kept::Kept;
pub(crate) use passed::{is_watching, not_passed};
