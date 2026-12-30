//! Everything of the standard library that the compiler knows by name (decision 0074).
//!
//! The compiler treats some declarations of the library in a special way: the effects that the
//! system handles, the traits that `deriving` writes, the types with a message of their own. No
//! other file of the compiler but `between.rs` has the path of a module. So a module that moves is one line in
//! [`paths`], and a declaration that moves to another module is one line in [`names`]. The tests
//! of `asterion-compile` say so if the library does not have something that is written here.

/// A declaration of the standard library that the compiler knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Known {
    /// The module that others import it from, such as `std/net/http`.
    pub module: &'static str,
    /// Its name.
    pub name: &'static str,
}

impl Known {
    /// How code writes it after an import of its module, such as `files.in_memory`.
    #[must_use]
    pub fn in_code(&self) -> String {
        let last = self.module.rsplit('/').next().unwrap_or(self.module);
        format!("{last}.{}", self.name)
    }
}

/// Names the paths of modules, and lists all of them.
macro_rules! modules {
    ($($name:ident = $path:literal;)*) => {
        $(
            #[doc = concat!("`", $path, "`")]
            pub const $name: &str = $path;
        )*

        /// All of them.
        pub(super) const ALL: &[&str] = &[$($name),*];
    };
}

/// Names declarations with their modules, and lists all of them.
macro_rules! declarations {
    ($($constant:ident = $module:ident $name:literal;)*) => {
        $(
            #[doc = concat!("`", $name, "`")]
            pub const $constant: Known = Known {
                module: paths::$module,
                name: $name,
            };
        )*

        /// All of them.
        pub(super) const ALL: &[Known] = &[$($constant),*];
    };
}

/// The paths of the modules that the compiler knows.
pub mod paths {
    /// The library as a whole: the first part of all of its paths.
    pub const LIBRARY: &str = "std";

    /// The folder of what needs no import, and of the modules of types that every module knows.
    pub const CORE: &str = "std/core";

    modules! {
        ARGS = "std/system/args";
        ARGS_READER = "std/system/args/reader";
        ARRAY = "std/core/array";
        ASYNC = "std/async";
        ASYNC_SCOPE = "std/async/scope";
        BROWSER = "std/web/page/browser";
        CHAR = "std/core/char";
        COMPARE = "std/core/compare";
        CONSOLE = "std/core/output";
        DATABASE = "std/database";
        DATABASE_CELL = "std/database/cell";
        DATABASE_COLUMN = "std/database/column";
        DATABASE_QUERY = "std/database/query";
        DATABASE_ROW = "std/database/row";
        DEBUG = "std/debug";
        DECIMAL = "std/core/decimal/number";
        EMBED = "std/system/embed";
        ENCODING = "std/encoding";
        ENCODING_DERIVED = "std/encoding/inner/derived";
        ENV = "std/system/env";
        FILES = "std/system/files";
        FILES_FILE = "std/system/files/file";
        FILES_WHOLE = "std/system/files/whole";
        FLOAT = "std/core/float";
        FOREIGN = "std/foreign";
        GRPC = "std/net/grpc";
        GRPC_HEALTH_MESSAGES = "std/net/grpc/health/messages";
        GRPC_LINK = "std/net/grpc/inner/link";
        GRPC_STATUS_MESSAGE = "std/net/grpc/inner/rpc_status";
        GRPC_STUBS = "std/net/grpc/stubs";
        HTML = "std/text/html";
        HTTP = "std/net/http";
        HTTP_CLIENT = "std/net/http/client";
        HTTP_REQUEST = "std/net/http/request";
        HTTP_RESPONSE = "std/net/http/response";
        HTTP_ROUTE = "std/net/http/route";
        HTTP_SENDING = "std/net/http/sending";
        INSPECT = "std/observe/inspect";
        INTEGER = "std/core/integer";
        ITER = "std/core/iter";
        JSON_READ = "std/encoding/json/read";
        KAFKA = "std/net/kafka";
        LIST = "std/core/list";
        LOG = "std/observe/log";
        MAP = "std/core/map";
        METRICS = "std/observe/metrics";
        NUMBER_ERROR = "std/core/number_error";
        NUMERIC = "std/core/numeric";
        OAUTH = "std/web/oauth";
        OAUTH_PRETEND = "std/web/oauth/pretend";
        OPERATORS = "std/core/operators";
        OPTION = "std/core/option";
        POSTGRES = "std/database/postgres";
        PROCESSES = "std/system/processes";
        PROTO = "std/encoding/proto";
        PROTO_CODING = "std/encoding/proto/coding";
        PROTO_WELL_KNOWN = "std/encoding/proto/well_known";
        PROTO_WELL_KNOWN_MESSAGES = "std/encoding/proto/well_known/messages";
        PROTO_WELL_KNOWN_WRAPPERS = "std/encoding/proto/well_known/wrappers";
        RANDOM = "std/system/random";
        RANGE = "std/core/range";
        RECORD = "std/core/record";
        REDIS = "std/database/redis";
        REGEX = "std/text/regex";
        REMOTE = "std/net/remote";
        REMOTE_CALLING = "std/net/remote/calling";
        RESULT = "std/core/result";
        SECRET = "std/core/secret";
        SESSIONS = "std/web/sessions";
        SET = "std/core/set";
        SETTINGS = "std/system/settings";
        SQLITE = "std/database/sqlite";
        STORAGE = "std/cloud/storage";
        STREAM = "std/core/stream";
        STRING = "std/core/string";
        SYSTEM_CONSOLE = "std/system/console";
        TAR = "std/system/tar";
        TESTING = "std/testing";
        TESTING_ARBITRARY = "std/testing/arbitrary";
        TESTING_COMPARED = "std/testing/compared";
        TCP = "std/net/tcp";
        TIME = "std/time";
        TRACE = "std/observe/trace";
        UUID = "std/system/uuid";
        URLS = "std/net/urls";
        VISIT = "std/web/page/visit";
        ZIP = "std/system/zip";
    }
}

/// The declarations that the compiler knows, each with its module.
pub mod names {
    use super::{Known, paths};

    declarations! {
        ARBITRARY = TESTING "Arbitrary";
        ARGUMENTS = ARGS "Arguments";
        ASSERT_PANICS = TESTING "assert_panics";
        ASYNC = ASYNC "Async";
        ASYNC_SIMULATE = ASYNC "simulate";
        BROWSER = BROWSER "Browser";
        CHANNEL = ASYNC "Channel";
        CLOCK = TIME "Clock";
        CLOCK_AT = TIME "clock_at";
        CONSOLE = CONSOLE "Console";
        CONSOLE_COLLECTED = SYSTEM_CONSOLE "collected";
        DATABASE_EFFECT = DATABASE "Database";
        DATABASE_IN_MEMORY = SQLITE "in_memory";
        DATE_TAG = TIME "date";
        DECIMAL_TAG = DECIMAL "decimal";
        DURATION_TAG = TIME "duration";
        DECODE = ENCODING "Decode";
        EMBED_BYTES = EMBED "bytes";
        EMBED_FOLDER = EMBED "folder";
        EMBED_TEXT = EMBED "text";
        ENCODE = ENCODING "Encode";
        ENUMERATE = ARRAY "enumerate";
        ENV = ENV "Env";
        ENV_IN_MEMORY = ENV "in_memory";
        FEED = REMOTE "Feed";
        FIELD = RECORD "FieldOf";
        FIELD_MADE = RECORD "made";
        FILES = FILES "Files";
        FILES_IN_MEMORY = FILES "in_memory";
        FORALL = TESTING "forall";
        FROM_COLUMN = DATABASE "FromColumn";
        FROM_ROW = DATABASE "FromRow";
        GRPC = GRPC "Grpc";
        HTTP = HTTP "Http";
        HTTP_ANSWER = HTTP "answer";
        HTTP_ANSWERED = HTTP "answered";
        HTTP_SERVER = HTTP "HttpServer";
        HTTP_STREAM = HTTP "HttpStream";
        HTTP_TLS = HTTP "Tls";
        HTTP_WITHOUT_SERVER = HTTP "without_server";
        INSPECT = INSPECT "Inspect";
        IN_TEST = POSTGRES "in_test";
        IO = FOREIGN "IO";
        KAFKA = KAFKA "KafkaClient";
        KAFKA_COLLECTED = KAFKA "collected";
        KAFKA_EFFECT = KAFKA "Kafka";
        LIST = LIST "List";
        LOG = LOG "Log";
        LOG_IGNORED = LOG "ignored";
        LOG_WRITTEN = LOG "to_standard_error";
        MAP = MAP "Map";
        MAP_ERR = RESULT "map_err";
        METRICS = METRICS "Metrics";
        METRICS_IN_MEMORY = METRICS "in_memory";
        OAUTH = OAUTH "OAuth";
        OAUTH_IN_MEMORY = OAUTH_PRETEND "in_memory";
        OPTION_OK_OR = OPTION "ok_or";
        POSTGRES = POSTGRES "Postgres";
        PROCESSES = PROCESSES "Processes";
        PROCESS_ANSWERED = PROCESSES "answered";
        PROTO_UNKNOWN = PROTO "Unknown";
        RANDOM = RANDOM "Random";
        RANGE_WITHOUT_END = RANGE "range";
        RANGE_WITH_END = RANGE "range_with_end";
        QUERY = DATABASE_QUERY "Query";
        RANDOM_SEEDED = RANDOM "seeded";
        REDIS = REDIS "Redis";
        REDIS_IN_MEMORY = REDIS "in_memory";
        REDIS_IN_TEST = REDIS "in_test";
        REGEX_TAG = REGEX "regex";
        REMOTE_API = REMOTE "Api";
        RESULT_OK_OR = RESULT "ok_or";
        SECRET = SECRET "Secret";
        SESSIONS_IN_MEMORY = SESSIONS "in_memory";
        SESSION_STORE = SESSIONS "SessionStore";
        SET = SET "Set";
        SHAPED = ENCODING "Shaped";
        SPAWN = ASYNC_SCOPE "spawn";
        SQLITE = SQLITE "Sqlite";
        STORAGE = STORAGE "Storage";
        STORAGE_IN_MEMORY = STORAGE "in_memory";
        STREAM = STREAM "Stream";
        TASK = ASYNC "Task";
        TCP = TCP "Tcp";
        TCP_ANSWERED = TCP "answered";
        TIME_TAG = TIME "time";
        TO_ROW = DATABASE "ToRow";
        TO_SQL = DATABASE "ToSql";
        TRACE = TRACE "Trace";
        TRACE_IGNORED = TRACE "ignored";
        VALUE = ENCODING "Value";
        VISIT_OPEN = VISIT "open";
        ZIP = ARRAY "zip";
    }
}

/// The effects that the system handles (PRG-06).
pub const SYSTEM_EFFECTS: &[Known] = &[
    // Files and folders (PRG-13, PRG-53).
    names::FILES,
    // Other programs (PRG-60).
    names::PROCESSES,
    // Network connections (PRG-17).
    names::TCP,
    // Requests to other services (PRG-16).
    names::HTTP,
    // Web servers that answer requests (PRG-18), and what comes and goes in parts.
    names::HTTP_SERVER,
    names::HTTP_STREAM,
    names::POSTGRES,
    names::GRPC,
    names::SQLITE,
    names::KAFKA,
    names::BROWSER,
    names::RANDOM,
    names::CLOCK,
    // Standard output, error, and input (PRG-11).
    names::CONSOLE,
    names::INSPECT,
    names::ENV,
    // Waiting without using the processor (EFF-20).
    names::ASYNC,
    // Calls to foreign code (PRG-08).
    names::IO,
];

/// A function of a trait of the prelude.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfTrait {
    /// The trait.
    pub of: &'static str,
    /// The function.
    pub name: &'static str,
}

/// What `2` calls in generic code, such as `number * 2` with `N: Integer` (TYP-85).
pub const WHOLE_LITERAL: OfTrait = OfTrait {
    of: "Numeric",
    name: "from_u64",
};

/// What `0.5` calls there.
pub const FLOAT_LITERAL: OfTrait = OfTrait {
    of: "Float",
    name: "from_f64",
};

/// Both.
pub const LITERALS: &[OfTrait] = &[WHOLE_LITERAL, FLOAT_LITERAL];

/// The traits of the prelude whose functions compare and calculate with numbers. A function that asks for
/// one of them is made for each type of number that a program uses it with (TYP-84).
pub const CALCULATING: &[&str] = &[
    "Add", "Div", "Eq", "Float", "Integer", "Mul", "Neg", "Numeric", "One", "Ord", "Rem", "Step",
    "Sub", "Zero",
];

/// The traits of the prelude that only the types of numbers of the language have (TYP-73).
pub const OF_NUMBERS: &[&str] = &["Float", "Integer", "Numeric"];

/// The modules that all code can use without an import: those of the types and functions that every
/// module knows (MOD-19).
pub const ALWAYS: &[&str] = &[
    paths::ARRAY,
    paths::CHAR,
    paths::COMPARE,
    paths::CONSOLE,
    paths::DEBUG,
    paths::FLOAT,
    paths::INTEGER,
    paths::ITER,
    paths::LIST,
    paths::MAP,
    paths::NUMBER_ERROR,
    paths::NUMERIC,
    paths::OPERATORS,
    paths::OPTION,
    paths::RANGE,
    paths::RESULT,
    paths::SET,
    paths::STRING,
    paths::TESTING_COMPARED,
];

/// Where the names of earlier versions of the library are now, one line for each (MOD-42). The top of
/// the file explains its form.
pub const MOVED: &str = include_str!("../../../../stdlib/moved.txt");

/// The types that every module knows and whose functions are in another module than the one that
/// declares them, with that module (MOD-19).
pub const FUNCTIONS_OF: &[Known] = &[
    functions_of("Array", paths::ARRAY),
    functions_of("Char", paths::CHAR),
    functions_of("List", paths::LIST),
    functions_of("Map", paths::MAP),
    functions_of("Option", paths::OPTION),
    functions_of("Ordering", paths::COMPARE),
    functions_of("Range", paths::RANGE),
    functions_of("Result", paths::RESULT),
    functions_of("Set", paths::SET),
    functions_of("String", paths::STRING),
];

const fn functions_of(name: &'static str, module: &'static str) -> Known {
    Known { module, name }
}

/// Every module that the compiler knows.
#[must_use]
pub fn all_modules() -> &'static [&'static str] {
    paths::ALL
}

/// Every declaration that the compiler knows.
#[must_use]
pub fn all_names() -> &'static [Known] {
    names::ALL
}

/// The module with the functions of a type that every module knows, if it is another one than the
/// one that declares the type.
#[must_use]
pub fn module_with_functions_of(name: &str) -> Option<&'static str> {
    let mut types = FUNCTIONS_OF.iter();
    types
        .find(|known| known.name == name)
        .map(|known| known.module)
}
