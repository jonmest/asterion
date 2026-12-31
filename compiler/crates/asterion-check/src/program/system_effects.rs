//! The effects that the system handles, and what handles them in a test.

pub(crate) use asterion_spec::library::SYSTEM_EFFECTS;
use asterion_spec::library::{Known, names};

/// The advice for a program with the effect `Test` (MOD-30).
pub(crate) const ONLY_IN_TESTS: &str = "move the call into a `test`, or into a function that only tests \
                                        call and that has `does Test` in its type";

/// What is wrong with a call that has the effect `Test` outside of a test (MOD-30).
pub(crate) fn only_in_tests(called: Option<&str>) -> String {
    let called = called.map_or_else(|| "this".to_owned(), |name| format!("`{name}`"));
    format!("{called} can only be called inside a test")
}

/// What handles an effect of the system in a test (MOD-23).
pub(crate) struct ForTests {
    pub(crate) effect: Known,
    /// The function of the library that handles it.
    handler: Known,
    /// The advice for whoever forgot it, before and after the name of the function.
    around: [&'static str; 2],
}

impl ForTests {
    const fn new(effect: Known, handler: Known, around: [&'static str; 2]) -> Self {
        Self {
            effect,
            handler,
            around,
        }
    }

    /// The advice for whoever forgot it.
    pub(crate) fn advice(&self) -> String {
        let [before, after] = self.around;
        format!("{before}{}{after}", self.handler.in_code())
    }
}

const EMPTY: [&str; 2] = [
    "write `with ",
    "` before it, which is empty and needs no server",
];
const IGNORED: [&str; 2] = ["write `with ", "` before it, which drops all of it"];

/// The effects that the library can handle in a test.
pub(crate) const FOR_TESTS: &[ForTests] = &[
    ForTests::new(
        names::FILES,
        names::FILES_IN_MEMORY,
        [
            "write `with ",
            "(contents: [])` before it, which has files without a disk",
        ],
    ),
    ForTests::new(names::CONSOLE, names::CONSOLE_COLLECTED, COLLECTED),
    ForTests::new(
        names::RANDOM,
        names::RANDOM_SEEDED,
        [
            "write `with ",
            "(7)` before it, which gives the same values every time",
        ],
    ),
    ForTests::new(
        names::ASYNC,
        names::ASYNC_SIMULATED,
        [
            "write `with ",
            "` before it, in which waiting takes no time",
        ],
    ),
    ForTests::new(
        names::CLOCK,
        names::CLOCK_AT,
        [
            "write `with ",
            "(time)` before it, where the time never changes, or `with async.simulated` for code \
             that waits",
        ],
    ),
    ForTests::new(
        names::ENV,
        names::ENV_IN_MEMORY,
        [
            "write `with ",
            "(arguments: [...], variables: [...])` before it, which has only these",
        ],
    ),
    ForTests::new(
        names::DATABASE_EFFECT,
        names::DATABASE_IN_MEMORY,
        [
            "write `with ",
            "` before it, which is a new database without a server",
        ],
    ),
    ForTests::new(
        names::PROCESSES,
        names::PROCESS_ANSWERED,
        [
            "`",
            "` handles it with a function that plays the other program",
        ],
    ),
    ForTests::new(
        names::HTTP,
        names::HTTP_ANSWERED,
        ["`", "` handles it with a function that plays the server"],
    ),
    ForTests::new(
        names::HTTP_SERVER,
        names::HTTP_ANSWER,
        ["`", "` asks the routes of a service without a server"],
    ),
    ForTests::new(
        names::HTTP_STREAM,
        names::HTTP_WITHOUT_SERVER,
        [
            "write `with ",
            "` before it, for routes whose answers come in parts",
        ],
    ),
    ForTests::new(names::REDIS, names::REDIS_IN_MEMORY, EMPTY),
    ForTests::new(names::STORAGE, names::STORAGE_IN_MEMORY, EMPTY),
    ForTests::new(names::SESSION_STORE, names::SESSIONS_IN_MEMORY, EMPTY),
    ForTests::new(
        names::KAFKA_EFFECT,
        names::KAFKA_COLLECTED,
        ["`", " { ... }` around it gives the messages that were sent"],
    ),
    ForTests::new(names::LOG, names::LOG_IGNORED, IGNORED),
    ForTests::new(names::TRACE, names::TRACE_IGNORED, IGNORED),
    ForTests::new(
        names::METRICS,
        names::METRICS_IN_MEMORY,
        ["write `with ", "` before it, which counts without sending"],
    ),
    ForTests::new(
        names::OAUTH,
        names::OAUTH_PRETENDED,
        [
            "write `with ",
            "([...])` before it, which plays the provider",
        ],
    ),
    ForTests::new(
        names::TCP,
        names::TCP_ANSWERED,
        ["`", "` handles it with a function that plays the server"],
    ),
    ForTests::new(
        names::BROWSER,
        names::VISIT_OPEN,
        ["`", "` uses a page without a browser"],
    ),
];

const COLLECTED: [&str; 2] = ["`", " { ... }` around it gives what was written"];
