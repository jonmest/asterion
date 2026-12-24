//! All files of a program together, and the steps that run on all of them.

pub(crate) mod checking;
mod completion;
mod declarations;
mod declared;
pub(crate) mod editor;
mod index;
mod library;
pub(crate) mod lower;
mod members;
mod outline;
mod places;
mod program;
mod steps;

pub(crate) use declarations::Resolved;
pub use editor::candidate::{Candidate, CandidateKind, NewImport};
pub(crate) use editor::outside;
pub use editor::rename::{Audience, Declared, Imported, NameKind, RenameProblem, Use};
pub use editor::{Inlay, InlayKind};
pub use index::{Index, Spot};
pub(crate) use library::{Prepared, without};
pub use outline::{Outline, OutlineKind};
pub use places::Referred;
pub(crate) use program::{Link, LookedAt, Project};
