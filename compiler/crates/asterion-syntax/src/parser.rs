//! The machinery of the parser. What it looks for is defined in `grammar`.
//!
//! The grammar does not build a tree. It writes a list of events, which `build` turns into one and
//! puts comments and whitespace back (PAT-05).

mod braces;
mod build;
mod context;
mod events;
mod foreign;
mod input;
mod mistakes;
mod recover;
mod state;
mod words;
mod written;

pub(crate) use context::{Braces, Context};
pub(crate) use events::{Completed, Marker};
pub(crate) use foreign::{Base, RecordItem, WrittenImport, WrongUpdate};
pub(crate) use input::Spacing;
pub(crate) use mistakes::Commas;
pub(crate) use recover::NO_VALUE;
pub(crate) use state::{NameCase, Parser, parse};
pub(crate) use written::{Changing, Conditional, Part};
