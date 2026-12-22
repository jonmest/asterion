//! Diagnostics as data. How they look is decided by `asterion-render` and the language server.

mod difference;
mod ice;
mod report;
mod sink;

pub use difference::{Difference, Item, List, Part, Side};
pub use report::{Edge, Edit, Fix, Hint, Label, Location, Report};
pub use sink::{Diagnostic, Diagnostics, ErrorReported, Severity};
