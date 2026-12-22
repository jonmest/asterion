//! Formats Asterion code in the one official style (ARC-24).
//!
//! Short code stays on one line and long code is split at the outermost brackets first. The steps of
//! long blocks get blank lines between them. Three things are kept as they were written: single
//! blank lines, a line break after the opening bracket of a block, record, array, or `match`, and
//! line breaks before `|>`, `.call()`, and `| Variant`. Other brackets, such as those of calls,
//! parameters, and types, break only if the line is too long or has too much on it.

mod comments;
mod doc;
mod format;
mod lists;
mod print;
mod rules;
mod spacing;

pub use format::{FormatError, format};
