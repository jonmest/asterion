//! Diagnostics as data. How they look is decided by `asterion-render` and the language server.

mod ice;
mod report;
mod sink;

pub use report::{Edit, Hint, Label, Location, Report};
pub use sink::{Diagnostic, Diagnostics, ErrorReported, Severity};
