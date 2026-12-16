//! The machinery of the parser. What it looks for is defined in `grammar`.
//!
//! The grammar does not build a tree. It writes a list of events, which `build` turns into one and
//! puts comments and whitespace back (PAT-05).

mod build;
mod context;
mod events;
mod input;
mod recover;
mod state;

pub(crate) use context::{Context, Records};
pub(crate) use events::{Completed, Marker};
pub(crate) use input::Spacing;
pub(crate) use state::{Parser, parse};
