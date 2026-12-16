//! Runs the real `asterion` program. Only for flags and exit codes (TST-02).

#[cfg(test)]
mod explain;
#[cfg(test)]
#[expect(
    clippy::disallowed_methods,
    reason = "these tests need files to format"
)]
mod fmt;
#[cfg(test)]
mod program;
