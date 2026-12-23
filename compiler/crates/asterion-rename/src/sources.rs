//! Where a repository has code: packages, single files, documents, comments, and texts in tests.

mod documents;
mod examples;
mod packages;
mod parts;
mod rust;
mod texts;

pub(crate) use documents::pieces as of_document;
pub(crate) use examples::pieces as of_comments;
pub(crate) use packages::{Program, below, of_sources, programs, with_ending};
pub(crate) use rust::pieces as of_rust;
pub(crate) use texts::{as_module, of_cases};
