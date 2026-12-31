//! What needs the whole program: what it uses, the order of its values, and what targets know of the
//! standard library.

mod joined;
mod known;
mod links;
mod loops;
mod maps;
mod parts;
mod places;
mod rounds;
mod tasks;
mod together;
mod used;
mod values;

pub use known::{Collection, Known, OrderOf, Walk, Walked};
pub use links::{Beginning, Links, ReachedFrom, Ways};
pub use loops::ForLoop;
pub use maps::FoundBy;
pub use tasks::{
    CodeOf, HandlerOf, SharedArguments, Unreachable, goes_on_after_resume, resumes_inside_handle,
};
pub(crate) use used::Search;
pub use used::{LibraryCode, Reach};
