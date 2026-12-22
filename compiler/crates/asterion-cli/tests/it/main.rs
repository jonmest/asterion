//! Runs the real `asterion` program. Only for flags and exit codes (TST-02).

#[cfg(test)]
mod commands;
#[cfg(test)]
mod counts;
#[cfg(test)]
mod explain;
#[cfg(test)]
#[expect(clippy::disallowed_methods, reason = "these tests need source files")]
mod files;
#[cfg(test)]
mod image;
#[cfg(test)]
mod install;
#[cfg(test)]
mod library;
#[cfg(test)]
mod processes;
#[cfg(test)]
mod program;
#[cfg(test)]
mod random;
#[cfg(test)]
mod services;
