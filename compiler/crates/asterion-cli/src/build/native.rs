//! Native programs: executables for Linux on x86-64 or arm64 (decision 0027), and running them.

mod executable;
mod launch;
mod mir;
mod starts;

pub(crate) use executable::{Prepared, folder_of, prepared};
pub(crate) use executable::{build, built, for_debugger, run, test};
pub(crate) use launch::with_this;
