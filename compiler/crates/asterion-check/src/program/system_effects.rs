//! The effects of the system, and the modules that declare them.

/// The effects that the system handles, and the modules that declare them (PRG-06).
pub(crate) const SYSTEM_EFFECTS: &[SystemEffect] = &[
    FILES,
    FILE_SYSTEM,
    PROCESSES,
    NET,
    HTTP,
    HTTP_SERVER,
    HTTP_SETUP,
    HTTPS_CLIENT,
    HTTP_PARTS,
    POSTGRES,
    GRPC,
    SQLITE,
    KAFKA,
    BROWSER,
    SystemEffect {
        module: "std/random",
        name: "Random",
    },
    SystemEffect {
        module: "std/clock",
        name: "Clock",
    },
    CONSOLE,
    STANDARD_ERROR,
    SystemEffect {
        module: "std/inspect",
        name: "Inspect",
    },
    SystemEffect {
        module: "std/env",
        name: "Env",
    },
    ASYNC,
    IO,
];

/// Files and folders (PRG-13).
const FILES: SystemEffect = SystemEffect {
    module: "std/files",
    name: "Files",
};

/// Links, permissions, and temporary folders (PRG-53).
const FILE_SYSTEM: SystemEffect = SystemEffect {
    module: "std/files",
    name: "FileSystem",
};

/// Other programs (PRG-60).
const PROCESSES: SystemEffect = SystemEffect {
    module: "std/process",
    name: "Processes",
};

/// Standard input and output (PRG-11).
pub(crate) const CONSOLE: SystemEffect = SystemEffect {
    module: "std/console",
    name: "Console",
};

/// The output for errors and logs (PRG-33).
const STANDARD_ERROR: SystemEffect = SystemEffect {
    module: "std/console",
    name: "StandardError",
};

/// Waiting without using the processor (EFF-20).
pub(crate) const ASYNC: SystemEffect = SystemEffect {
    module: "std/async",
    name: "Async",
};

/// Network connections (PRG-17).
const NET: SystemEffect = SystemEffect {
    module: "std/net",
    name: "Net",
};

/// Requests to web servers (PRG-16).
pub(crate) const HTTP: SystemEffect = SystemEffect {
    module: "std/http",
    name: "Http",
};

/// Web servers that answer requests (PRG-18).
const HTTP_SERVER: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpServer",
};

/// Requests that present a certificate (PRG-16).
const HTTPS_CLIENT: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpsClient",
};

/// Web servers with settings (PRG-18).
const HTTP_SETUP: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpSetup",
};

/// The client of Postgres (PRG-28).
const POSTGRES: SystemEffect = SystemEffect {
    module: "std/postgres",
    name: "Postgres",
};

/// Servers and calls of gRPC (PRG-75).
const GRPC: SystemEffect = SystemEffect {
    module: "std/grpc",
    name: "Grpc",
};

/// `SQLite` in the process of the program (PRG-70).
const SQLITE: SystemEffect = SystemEffect {
    module: "std/sqlite",
    name: "Sqlite",
};

/// The client of Kafka (PRG-31).
const KAFKA: SystemEffect = SystemEffect {
    module: "std/kafka",
    name: "Kafka",
};

/// The window of a browser with a page in it (PRG-90).
pub(crate) const BROWSER: SystemEffect = SystemEffect {
    module: "std/page/browser",
    name: "Browser",
};

/// Bodies in parts, for web servers and requests (PRG-19).
const HTTP_PARTS: SystemEffect = SystemEffect {
    module: "std/http",
    name: "HttpParts",
};

/// Marks calls to foreign code (PRG-08).
pub(crate) const IO: SystemEffect = SystemEffect {
    module: "std/foreign",
    name: "IO",
};

/// An effect that the system handles.
pub(crate) struct SystemEffect {
    pub(crate) module: &'static str,
    pub(crate) name: &'static str,
}

/// What handles an effect of the system in a test: the module of the library that declares both, the
/// effect, and what to write (MOD-23).
pub(crate) const FOR_TESTS: &[(&str, &str, &str)] = &[
    ("std/files", "Files", FILES_IN_MEMORY),
    ("std/files", "FileSystem", FILES_IN_MEMORY),
    ("std/console", "Console", COLLECTED),
    ("std/console", "StandardError", COLLECTED),
    (
        "std/random",
        "Random",
        "write `with random.seeded(7)` before it, which gives the same values every time",
    ),
    (
        "std/async",
        "Async",
        "write `with async.simulate` before it, in which waiting takes no time",
    ),
    (
        "std/process",
        "Processes",
        "`process.answered` handles it with a function that plays the other program",
    ),
    (
        "std/http",
        "Http",
        "`http.answered` handles it with a function that plays the server",
    ),
    (
        "std/page/browser",
        "Browser",
        "`visit.open` of `std/page/visit` uses a page without a browser",
    ),
];

const FILES_IN_MEMORY: &str =
    "write `with files.in_memory([])` before it, which has files without a disk";

const COLLECTED: &str = "`console.collected { ... }` around it gives what was written";
