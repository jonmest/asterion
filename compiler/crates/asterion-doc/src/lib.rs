//! The documentation of packages: what their modules offer to others, with the comments above it.
//!
//! [`read`] makes [`Module`]s from source text. They are shown in a terminal ([`terminal`]), as a
//! page of Markdown ([`markdown`]), or as a website ([`website`]). [`examples`] finds the code in
//! the comments, which the tests of a package run.

pub mod examples;
pub mod markdown;
mod members;
mod modules;
mod names;
mod reading;
mod search;
pub mod terminal;
mod traits;
pub mod website;
mod written;

pub use modules::{Item, Kind, Member, Module, ModuleText};
pub use reading::read;
pub use search::{Answer, Found, find};
