//! `Options` of `std/postgres`: how to reach a database, and how much of it to use.

use std::time::Duration;

use asterion_runtime_database::Problem;
use asterion_runtime_objects::objects;
use asterion_runtime_values::text;

use crate::address::Target;

/// How to reach a database, and how much of it to use.
#[derive(Clone)]
pub(crate) struct Settings {
    pub(crate) target: Target,
    pub(crate) connections: usize,
    pub(crate) wait: Duration,
    pub(crate) limit: Duration,
    pub(crate) care: Care,
}

/// How a pool looks after its connections. A program cannot choose this.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Care {
    /// How often it looks at those that nobody uses.
    pub(crate) every: Duration,
    /// Nobody used one for so long that the server is asked first whether it is still there.
    pub(crate) doubt: Duration,
    /// One that nobody used for so long is closed, if it is not the last one.
    pub(crate) idle: Duration,
    /// One that is as old as this is closed when another one is open in its place.
    pub(crate) age: Duration,
    /// How long the server has to answer whether it is there, or what became of a statement.
    pub(crate) answer: Duration,
}

impl Default for Care {
    fn default() -> Care {
        Care {
            every: Duration::from_secs(15),
            doubt: Duration::from_secs(10),
            idle: Duration::from_secs(5 * 60),
            age: Duration::from_secs(30 * 60),
            answer: Duration::from_secs(1),
        }
    }
}

impl Settings {
    /// The settings of an `Options` of the program.
    pub(crate) fn from_object(options: u64) -> Result<Settings, Problem> {
        let millis = |field: u32| Duration::from_millis(objects::field(options, field));
        Ok(Settings::new(
            Target::read(&text::string(objects::field(options, 0)))?,
            objects::field(options, 1),
            millis(2),
            millis(3),
        ))
    }

    pub(crate) fn new(
        target: Target,
        connections: u64,
        wait: Duration,
        limit: Duration,
    ) -> Settings {
        Settings {
            target,
            // No connection at all would let every statement wait until its time is up.
            connections: usize::try_from(connections)
                .unwrap_or(usize::MAX)
                .clamp(1, 10_000),
            wait,
            limit,
            care: Care::default(),
        }
    }
}
