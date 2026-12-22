//! The effects that the system handles.

/// The targets that do the same.
const TARGETS: [&str; 2] = ["native", "browser"];

mod browser;
mod deadline;
mod files_waiting;
mod general;
mod http;
mod net;
#[cfg(unix)]
mod signals;
mod stops;
mod tasks;
mod waiting;
pub(crate) mod web_server;
mod whole_files;
