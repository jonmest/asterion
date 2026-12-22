//! All files of a program together, and the steps that run on all of them.

pub(crate) mod checking;
mod completion;
mod declarations;
mod declared;
mod editor;
mod index;
mod library;
mod lower;
mod members;
mod outline;
mod places;
mod program;
mod reuse;

pub use completion::{Candidate, CandidateKind};
pub(crate) use declarations::Resolved;
pub use editor::rename::{RenameEdit, RenameKind, RenamePlan, RenameProblem, RenameTarget};
pub use editor::{Inlay, InlayKind};
pub use index::{Index, Spot};
pub(crate) use library::Prepared;
pub use outline::{Outline, OutlineKind};
pub use places::Referred;
pub(crate) use program::{Link, Project};
