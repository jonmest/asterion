//! Running a command again after each change (CMD-02), and what `asterion dev` shares with that
//! (CMD-08): finding out that files changed, and a program that ends when it is no longer wanted.

mod again;
mod clock;
mod current;
mod files;
mod keeper;
mod kept;
mod loaded;
mod passed;

pub(crate) use again::{Watching, flag};
pub(crate) use clock::Moment;
pub(crate) use current::{Current, Keyboard, Setting, Start};
pub(crate) use files::{Directly, Watched, named};
pub(crate) use keeper::{COMMAND, command, keep};
pub(crate) use kept::{Kept, Stopped};
pub(crate) use loaded::Loaded;
pub(crate) use passed::{is_watching, not_passed};
