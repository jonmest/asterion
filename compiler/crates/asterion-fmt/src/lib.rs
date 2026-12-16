//! Formats Asterion code in the one official style (ARC-24).
//!
//! Short code stays on one line and long code is split at the outermost brackets first. Three things
//! are kept as they were written: single blank lines, a line break after an opening bracket, and
//! line breaks before `|>`, `.call()`, and `| Variant`.

mod comments;
mod doc;
mod format;
mod lists;
mod rules;

pub use format::{FormatError, format};
