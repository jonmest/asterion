//! Shows diagnostics to people in a terminal, or to other programs as JSON.

mod difference;
mod json;
mod layout;
mod sources;
mod terminal;

pub use json::to_json;
pub use sources::Sources;
pub use terminal::{Color, to_terminal};
