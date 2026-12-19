//! All files of a program together, and the steps that run on all of them.

mod checking;
mod declarations;
mod index;
mod library;
mod lower;
mod outline;
mod places;
mod program;
mod reuse;

pub(crate) use declarations::Resolved;
pub use index::{Index, Spot};
pub(crate) use library::Prepared;
pub use outline::{Outline, OutlineKind};
pub use places::Referred;
pub(crate) use program::{Link, Project};
