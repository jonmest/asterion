//! What the dependencies of a program can do (PKG-11, PKG-12).

mod audit;
mod given;

pub use audit::Audited;
pub(crate) use audit::{Audit, audit, of_main};
