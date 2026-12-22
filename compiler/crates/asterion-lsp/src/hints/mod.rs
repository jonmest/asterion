//! Hints about places where a program can stop because of a panic, and the quick fixes for them and
//! for errors.

mod fix;
mod imports;
mod layout;
mod record;
mod reported;
mod scan;
mod table;
mod walk;
mod warned;

pub(crate) use fix::{Place, actions};
pub(crate) use imports::Imports;
pub(crate) use reported::actions as reported_actions;
pub(crate) use walk::of;
