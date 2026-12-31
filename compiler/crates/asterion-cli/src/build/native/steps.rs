//! How long each step of a native build takes, for whoever works on the compiler
//! (`ASTERION_DEBUG_TIME`). Nothing that is built depends on it.

use std::io::{self, Write};

use crate::disk;
use crate::tools::watch::Moment;

/// The steps from here on.
pub(super) struct Steps {
    /// When the last one was done. `None` if nobody wants to know.
    last: Option<Moment>,
}

impl Steps {
    pub(super) fn new() -> Self {
        let is_wanted = disk::variable("ASTERION_DEBUG_TIME").is_some();
        Self {
            last: is_wanted.then(Moment::now),
        }
    }

    /// Says how long the step took that is done now.
    pub(super) fn done(&mut self, step: &str, err: &mut impl Write) -> io::Result<()> {
        if let Some(last) = &mut self.last {
            let milliseconds = last.passed().as_secs_f64() * 1000.0;
            writeln!(err, "time: {milliseconds:7.1} ms for {step}")?;
            *last = Moment::now();
        }
        Ok(())
    }
}
