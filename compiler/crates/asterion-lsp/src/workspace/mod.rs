//! The open documents and their packages, and the packages that use those.

mod analyses;
mod dependents;
mod documents;
mod library;

pub(crate) use analyses::{Analyzed, Program};
pub(crate) use documents::{Around, Document, Publication, Workspace};
pub(crate) use library::Depth;
