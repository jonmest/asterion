//! The open documents and their packages, and the packages that use those.

mod dependents;
mod documents;

pub(crate) use documents::{Analyzed, Around, Document, Program, Publication, Workspace};
