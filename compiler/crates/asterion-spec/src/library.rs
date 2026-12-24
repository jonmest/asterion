//! Everything of the standard library that the compiler knows by name (decision 0074).
//!
//! The compiler treats some declarations of the library in a special way: the effects that the
//! system handles, the traits that `deriving` writes, the types with a message of their own. No
//! other file of the compiler has the path of a module. So a module that moves is one line in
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
        ARGS = "std/args";
        ARRAY = "std/core/array";
        ASYNC = "std/async";
        ASYNC_SCOPE = "std/async/scope";
        BROWSER = "std/web/page/browser";
        CHAR = "std/core/char";
        COMPARE = "std/core/compare";
        CONSOLE = "std/console";
        DATABASE = "std/database";
        DATABASE_CELL = "std/database/cell";
        DATABASE_COLUMN = "std/database/column";
        DATABASE_QUERY = "std/database/query";
        DATABASE_ROW = "std/database/row";
        DEBUG = "std/debug";
        DECIMAL = "std/core/decimal/number";
        DYNAMO = "std/dynamo";
        ENCODING = "std/encoding";
        ENCODING_DERIVED = "std/encoding/inner/derived";
        ENCODING_READING = "std/encoding/inner/reading";
        ENV = "std/env";
        FILES = "std/files";
        FLOAT = "std/core/float";
        FOREIGN = "std/foreign";
        GRPC = "std/net/grpc";
        GRPC_HEALTH_MESSAGES = "std/net/grpc/health/messages";
        GRPC_LINK = "std/net/grpc/inner/link";
        GRPC_STATUS_MESSAGE = "std/net/grpc/inner/rpc_status";
        GRPC_STUBS = "std/net/grpc/stubs";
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
        MAP = "std/core/map";
        NUMBER_ERROR = "std/core/number_error";
        NUMERIC = "std/core/numeric";
        OPERATORS = "std/core/operators";
        OPTION = "std/core/option";
        PACKED = "std/packed";
        POSTGRES = "std/database/postgres";
        PROCESS = "std/process";
        PROPERTY = "std/property";
        PROTO = "std/encoding/proto";
        PROTO_CODING = "std/encoding/proto/coding";
        PROTO_WELL_KNOWN = "std/encoding/proto/well_known";
        PROTO_WELL_KNOWN_MESSAGES = "std/encoding/proto/well_known/messages";
        PROTO_WELL_KNOWN_WRAPPERS = "std/encoding/proto/well_known/wrappers";
        RANDOM = "std/random";
        RANGE = "std/core/range";
        REGEX = "std/text/regex";
        REMOTE = "std/net/remote";
        REMOTE_CALLING = "std/net/remote/calling";
        RESULT = "std/core/result";
        SECRET = "std/core/secret";
        SET = "std/core/set";
        SQLITE = "std/database/sqlite";
        STREAM = "std/core/stream";
        STRING = "std/core/string";
        TESTING = "std/testing";
        TCP = "std/net/tcp";
        TIME = "std/time";
        URLS = "std/net/urls";
        VISIT = "std/web/page/visit";
    }
}

/// The declarations that the compiler knows, each with its module.
pub mod names {
    use super::{Known, paths};

    declarations! {
        ARBITRARY = PROPERTY "Arbitrary";
        ARGUMENTS = ARGS "Arguments";
        ASSERT_PANICS = TESTING "assert_panics";
        ASYNC = ASYNC "Async";
        ASYNC_SIMULATE = ASYNC "simulate";
        BROWSER = BROWSER "Browser";
        CHANNEL = ASYNC "Channel";
        CLOCK = TIME "Clock";
        CONSOLE = CONSOLE "Console";
        CONSOLE_COLLECTED = CONSOLE "collected";
        DATE_TAG = TIME "date";
        DECIMAL_TAG = DECIMAL "decimal";
        DURATION_TAG = TIME "duration";
        DECODE = ENCODING "Decode";
        ENCODE = ENCODING "Encode";
        ENUMERATE = ARRAY "enumerate";
        ENV = ENV "Env";
        FEED = REMOTE "Feed";
        FILES = FILES "Files";
        FILES_IN_MEMORY = FILES "in_memory";
        FORALL = PROPERTY "forall";
        FROM_ATTRIBUTE = DYNAMO "FromAttribute";
        FROM_COLUMN = DATABASE "FromColumn";
        FROM_ROW = DATABASE "FromRow";
        GRPC = GRPC "Grpc";
        HTTP = HTTP "Http";
        HTTP_ANSWERED = HTTP "answered";
        HTTP_SERVER = HTTP "HttpServer";
        HTTP_STREAM = HTTP "HttpStream";
        HTTP_TLS = HTTP "Tls";
        INSPECT = INSPECT "Inspect";
        IN_TEST = POSTGRES "in_test";
        IO = FOREIGN "IO";
        KAFKA = KAFKA "KafkaClient";
        LIST = LIST "List";
        MAP = MAP "Map";
        MAP_ERR = RESULT "map_err";
        OPTION_OK_OR = OPTION "ok_or";
        PACKED_BYTES = PACKED "bytes";
        PACKED_TEXT = PACKED "text";
        POSTGRES = POSTGRES "Postgres";
        PROCESSES = PROCESS "Processes";
        PROCESS_ANSWERED = PROCESS "answered";
        RANDOM = RANDOM "Random";
        RANGE_WITHOUT_END = RANGE "range";
        RANGE_WITH_END = RANGE "range_with_end";
        QUERY = DATABASE_QUERY "Query";
        RANDOM_SEEDED = RANDOM "seeded";
        REGEX_TAG = REGEX "regex";
        REMOTE_API = REMOTE "Api";
        RESULT_OK_OR = RESULT "ok_or";
        SECRET = SECRET "Secret";
        SET = SET "Set";
        SHAPED = ENCODING "Shaped";
        SPAWN = ASYNC_SCOPE "spawn";
        SQLITE = SQLITE "Sqlite";
        STANDARD_ERROR = CONSOLE "StandardError";
        STREAM = STREAM "Stream";
        TASK = ASYNC "Task";
        TCP = TCP "Tcp";
        TIME_TAG = TIME "time";
        TO_ATTRIBUTE = DYNAMO "ToAttribute";
        TO_ROW = DATABASE "ToRow";
        TO_SQL = DATABASE "ToSql";
        VISIT_OPEN = VISIT "open";
        ZIP = ARRAY "zip";
    }
}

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
    paths::TESTING,
];

/// A module that only says what two others have to do with each other, such as how a date is
/// written into JSON. No module imports it: a program gets it if it has both of the others, so none of these two brings
/// the other one along.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Between {
    /// Its path.
    pub module: &'static str,
    /// The two others.
    pub of: [&'static str; 2],
}

const fn between(module: &'static str, of: [&'static str; 2]) -> Between {
    Between { module, of }
}

/// All modules of this kind.
pub const BETWEEN: &[Between] = &[
    between("std/async/patterns", [paths::ASYNC, paths::REGEX]),
    between("std/database/retry", [paths::ASYNC, paths::DATABASE]),
    between("std/encoding/retry", [paths::ASYNC, paths::ENCODING]),
    between("std/encoding/times", [paths::ENCODING, paths::TIME]),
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
