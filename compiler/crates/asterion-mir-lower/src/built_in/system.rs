//! The operations of the system effects that the native target runs with a function of the
//! runtime library.

use asterion_abi::RuntimeFunction;

/// An operation of a system effect and the function of the runtime library that does it.
struct SystemOperation {
    /// The effect that declares it.
    effect: &'static str,
    /// Its name in the effect.
    name: &'static str,
    /// The function of the runtime library that does it.
    runtime: RuntimeFunction,
}

/// An entry of the list.
const fn operation(
    effect: &'static str,
    name: &'static str,
    runtime: RuntimeFunction,
) -> SystemOperation {
    SystemOperation {
        effect,
        name,
        runtime,
    }
}

/// The operations of the system effects that the native target has.
const SYSTEM_OPERATIONS: &[SystemOperation] = &[
    operation("Console", "print", RuntimeFunction::Print),
    operation("Console", "print_line", RuntimeFunction::PrintLine),
    operation("Console", "is_terminal", RuntimeFunction::IsOutputTerminal),
    operation("Console", "read_line", RuntimeFunction::ReadLine),
    operation("Console", "read_all", RuntimeFunction::ReadAll),
    operation("StandardError", "print", RuntimeFunction::PrintError),
    operation(
        "StandardError",
        "print_line",
        RuntimeFunction::PrintErrorLine,
    ),
    operation(
        "StandardError",
        "is_terminal",
        RuntimeFunction::IsErrorTerminal,
    ),
    operation("Inspect", "tasks", RuntimeFunction::InspectTasks),
    operation("Inspect", "processor", RuntimeFunction::InspectProcessor),
    operation("Inspect", "memory", RuntimeFunction::InspectMemory),
    operation("Inspect", "numbers", RuntimeFunction::InspectNumbers),
    operation("Env", "args", RuntimeFunction::EnvArgs),
    operation("Env", "var", RuntimeFunction::EnvVar),
    operation("Env", "zone", RuntimeFunction::EnvZone),
    operation("Clock", "now", RuntimeFunction::ClockNow),
    operation("Clock", "elapsed_nanos", RuntimeFunction::ClockElapsedNanos),
    operation("Random", "bytes", RuntimeFunction::RandomBytes),
    operation("Files", "open", RuntimeFunction::FilesOpen),
    operation("Files", "read", RuntimeFunction::FilesRead),
    operation("Files", "read_line", RuntimeFunction::FilesReadLine),
    operation("Files", "write", RuntimeFunction::FilesWrite),
    operation("Files", "seek", RuntimeFunction::FilesSeek),
    operation("Files", "keep", RuntimeFunction::FilesKeep),
    operation("Files", "close", RuntimeFunction::FilesClose),
    operation("Files", "info", RuntimeFunction::FilesInfo),
    operation("Files", "list", RuntimeFunction::FilesList),
    operation("Files", "create_folder", RuntimeFunction::FilesCreateFolder),
    operation("Files", "move", RuntimeFunction::FilesMove),
    operation("Files", "remove", RuntimeFunction::FilesRemove),
    operation("FileSystem", "entries", RuntimeFunction::FilesEntries),
    operation(
        "FileSystem",
        "permissions",
        RuntimeFunction::FilesPermissions,
    ),
    operation(
        "FileSystem",
        "set_permissions",
        RuntimeFunction::FilesSetPermissions,
    ),
    operation(
        "FileSystem",
        "create_temporary_folder",
        RuntimeFunction::FilesCreateTemporaryFolder,
    ),
    operation("FileSystem", "remove_all", RuntimeFunction::FilesRemoveAll),
    operation("Processes", "run", RuntimeFunction::ProcessesRun),
    operation("Processes", "start", RuntimeFunction::ProcessesStart),
    operation("Processes", "read", RuntimeFunction::ProcessesRead),
    operation("Processes", "read_line", RuntimeFunction::ProcessesReadLine),
    operation("Processes", "write", RuntimeFunction::ProcessesWrite),
    operation("Processes", "end_input", RuntimeFunction::ProcessesEndInput),
    operation("Processes", "wait", RuntimeFunction::ProcessesWait),
    operation("Processes", "stop", RuntimeFunction::ProcessesStop),
    operation("Net", "listen", RuntimeFunction::NetListen),
    operation("Net", "accept", RuntimeFunction::NetAccept),
    operation("Net", "connect", RuntimeFunction::NetConnect),
    operation("Net", "connect_tls", RuntimeFunction::NetConnectTls),
    operation("Net", "read", RuntimeFunction::NetRead),
    operation("Net", "write", RuntimeFunction::NetWrite),
    operation("Net", "close", RuntimeFunction::NetClose),
    operation("Net", "stop", RuntimeFunction::NetStop),
    operation("HttpServer", "listen", RuntimeFunction::HttpListen),
    operation("HttpServer", "next", RuntimeFunction::HttpNext),
    operation("HttpServer", "read", RuntimeFunction::HttpRead),
    operation("HttpServer", "answer", RuntimeFunction::HttpAnswer),
    operation("HttpServer", "stop", RuntimeFunction::HttpStop),
    operation("HttpParts", "read", RuntimeFunction::HttpRead),
    operation("HttpParts", "answer", RuntimeFunction::HttpPartsAnswer),
    operation("HttpParts", "send", RuntimeFunction::HttpPartsSend),
    operation("HttpParts", "write", RuntimeFunction::HttpPartsWrite),
    operation("HttpParts", "end", RuntimeFunction::HttpPartsEnd),
    operation("HttpParts", "reply", RuntimeFunction::HttpPartsReply),
    operation("HttpParts", "stop", RuntimeFunction::HttpPartsStop),
    operation("Http", "open", RuntimeFunction::HttpOpen),
    operation("Http", "read", RuntimeFunction::HttpRead),
    operation("Http", "close", RuntimeFunction::HttpClose),
    operation("HttpsClient", "open", RuntimeFunction::HttpsOpen),
    operation("HttpSetup", "listen", RuntimeFunction::HttpSetupListen),
    operation("Postgres", "open", RuntimeFunction::PostgresOpen),
    operation("Postgres", "run", RuntimeFunction::DatabaseRun),
    operation("Postgres", "begin", RuntimeFunction::DatabaseBegin),
    operation("Postgres", "commit", RuntimeFunction::DatabaseCommit),
    operation("Postgres", "finish", RuntimeFunction::DatabaseFinish),
    operation("Postgres", "close", RuntimeFunction::DatabaseClose),
    operation("Sqlite", "open", RuntimeFunction::SqliteOpen),
    operation("Sqlite", "run", RuntimeFunction::DatabaseRun),
    operation("Sqlite", "begin", RuntimeFunction::DatabaseBegin),
    operation("Sqlite", "commit", RuntimeFunction::DatabaseCommit),
    operation("Sqlite", "finish", RuntimeFunction::DatabaseFinish),
    operation("Sqlite", "close", RuntimeFunction::DatabaseClose),
    operation("Grpc", "listen", RuntimeFunction::GrpcListen),
    operation("Grpc", "next", RuntimeFunction::GrpcNext),
    operation("Grpc", "stop", RuntimeFunction::GrpcStopServer),
    operation("Grpc", "open", RuntimeFunction::GrpcOpen),
    operation("Kafka", "open", RuntimeFunction::KafkaOpen),
    operation("Kafka", "send", RuntimeFunction::KafkaSend),
    operation("Kafka", "join", RuntimeFunction::KafkaJoin),
    operation("Kafka", "next", RuntimeFunction::KafkaNext),
    operation("Kafka", "done", RuntimeFunction::KafkaDone),
    operation("Kafka", "leave", RuntimeFunction::KafkaLeave),
    operation("Kafka", "close", RuntimeFunction::KafkaClose),
];

/// The effects of the system that the native target has.
pub(crate) const SYSTEM_EFFECTS: &[&str] = &[
    "Console",
    "StandardError",
    "Inspect",
    "Env",
    "Clock",
    "Random",
    "Files",
    "FileSystem",
    "Processes",
    "Net",
    "HttpServer",
    "HttpsClient",
    "HttpSetup",
    "HttpParts",
    "Http",
    "Postgres",
    "Sqlite",
    "Grpc",
    "Kafka",
];

/// The function of the runtime library for an operation of a system effect, if there is one.
pub(crate) fn runtime(effect: &str, operation: &str) -> Option<RuntimeFunction> {
    SYSTEM_OPERATIONS
        .iter()
        .find(|known| known.effect == effect && known.name == operation)
        .map(|known| known.runtime)
}
