//! Native programs: executables for Linux on x86-64 or arm64 (decision 0027), and running them.

mod executable;
mod launch;
mod memory;
mod mir;
mod start_file;
mod starts;
mod steps;

pub(crate) use executable::{Prepared, folder_of, prepared};
pub(crate) use executable::{build, built, for_debugger, run, test, to_run};
pub(crate) use launch::with_this;
pub(crate) use memory::{can_run, shared_in_memory};
