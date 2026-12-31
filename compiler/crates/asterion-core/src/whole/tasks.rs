//! Tasks that use a handler which does something after `resume` (EFF-58), and variables that a clause and
//! the code under its `handle` both use through a call (EFF-33).

mod find;
mod later;
mod names;
mod shared;
mod sites;
mod summary;
mod walk;

pub use find::{CodeOf, HandlerOf, Unreachable};
pub use later::{goes_on_after_resume, resumes_inside_handle};
pub use shared::SharedArguments;
