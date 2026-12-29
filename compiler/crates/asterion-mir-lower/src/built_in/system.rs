//! The operations of the system effects that the native target runs with a function of the
//! runtime library.

use asterion_abi::RuntimeFunction;
use asterion_spec::library::{Known, names};

/// An operation of a system effect and the function of the runtime library that does it.
struct SystemOperation {
    /// The effect that declares it.
    effect: Known,
    /// Its name in the effect.
    name: &'static str,
    /// The function of the runtime library that does it.
    runtime: RuntimeFunction,
}

/// An entry of the list.
const fn operation(effect: Known, name: &'static str, runtime: RuntimeFunction) -> SystemOperation {
    SystemOperation {
        effect,
        name,
        runtime,
    }
}

/// The operations of the system effects that the native target has.
const SYSTEM_OPERATIONS: &[SystemOperation] = &[
    operation(names::CONSOLE, "write", RuntimeFunction::Print),
    operation(names::CONSOLE, "write_bytes", RuntimeFunction::PrintBytes),
    operation(names::CONSOLE, "write_error", RuntimeFunction::PrintError),
    operation(names::CONSOLE, "read_line", RuntimeFunction::ReadLine),
    operation(names::CONSOLE, "read_bytes", RuntimeFunction::ReadBytes),
    operation(names::CONSOLE, "read_secret", RuntimeFunction::ReadSecret),
    operation(names::CONSOLE, "terminal", RuntimeFunction::Terminal),
    operation(names::INSPECT, "tasks", RuntimeFunction::InspectTasks),
    operation(
        names::INSPECT,
        "cpu_profile",
        RuntimeFunction::InspectProcessor,
    ),
    operation(
        names::INSPECT,
        "memory_profile",
        RuntimeFunction::InspectMemory,
    ),
    operation(names::INSPECT, "usage", RuntimeFunction::InspectNumbers),
    operation(names::ENV, "arguments", RuntimeFunction::EnvArgs),
    operation(names::ENV, "variable", RuntimeFunction::EnvVar),
    operation(names::ENV, "variables", RuntimeFunction::EnvVars),
    operation(names::CLOCK, "now", RuntimeFunction::ClockNow),
    operation(names::CLOCK, "elapsed", RuntimeFunction::ClockElapsed),
    operation(names::CLOCK, "zone", RuntimeFunction::ClockZone),
    operation(names::RANDOM, "bytes", RuntimeFunction::RandomBytes),
    operation(names::FILES, "open_file", RuntimeFunction::FilesOpen),
    operation(names::FILES, "replace_file", RuntimeFunction::FilesReplace),
    operation(names::FILES, "read_part", RuntimeFunction::FilesRead),
    operation(names::FILES, "next_line", RuntimeFunction::FilesReadLine),
    operation(names::FILES, "read_part_at", RuntimeFunction::FilesReadAt),
    operation(names::FILES, "write_part", RuntimeFunction::FilesWrite),
    operation(names::FILES, "write_part_at", RuntimeFunction::FilesWriteAt),
    operation(names::FILES, "go_to", RuntimeFunction::FilesSeek),
    operation(names::FILES, "place_in", RuntimeFunction::FilesPosition),
    operation(names::FILES, "resize", RuntimeFunction::FilesSetSize),
    operation(names::FILES, "sync_file", RuntimeFunction::FilesSync),
    operation(names::FILES, "lock_file", RuntimeFunction::FilesLock),
    operation(names::FILES, "lock_file_now", RuntimeFunction::FilesLockNow),
    operation(names::FILES, "unlock_file", RuntimeFunction::FilesUnlock),
    operation(names::FILES, "file_info", RuntimeFunction::FilesFileInfo),
    operation(names::FILES, "keep_file", RuntimeFunction::FilesKeep),
    operation(names::FILES, "close_file", RuntimeFunction::FilesClose),
    operation(names::FILES, "info", RuntimeFunction::FilesInfo),
    operation(names::FILES, "link_info", RuntimeFunction::FilesLinkInfo),
    operation(names::FILES, "entries", RuntimeFunction::FilesEntries),
    operation(
        names::FILES,
        "create_folder",
        RuntimeFunction::FilesCreateFolder,
    ),
    operation(
        names::FILES,
        "create_link",
        RuntimeFunction::FilesCreateLink,
    ),
    operation(
        names::FILES,
        "create_hard_link",
        RuntimeFunction::FilesCreateHardLink,
    ),
    operation(names::FILES, "read_link", RuntimeFunction::FilesReadLink),
    operation(names::FILES, "real_path", RuntimeFunction::FilesRealPath),
    operation(names::FILES, "move", RuntimeFunction::FilesMove),
    operation(names::FILES, "copy_file", RuntimeFunction::FilesCopyFile),
    operation(names::FILES, "copy_tree", RuntimeFunction::FilesCopyTree),
    operation(names::FILES, "remove", RuntimeFunction::FilesRemove),
    operation(names::FILES, "remove_all", RuntimeFunction::FilesRemoveAll),
    operation(
        names::FILES,
        "set_permissions",
        RuntimeFunction::FilesSetPermissions,
    ),
    operation(names::FILES, "set_owner", RuntimeFunction::FilesSetOwner),
    operation(
        names::FILES,
        "change_dates",
        RuntimeFunction::FilesChangeDates,
    ),
    operation(
        names::FILES,
        "create_temporary_folder",
        RuntimeFunction::FilesCreateTemporaryFolder,
    ),
    operation(names::FILES, "folder", RuntimeFunction::FilesFolder),
    operation(names::FILES, "space", RuntimeFunction::FilesSpace),
    operation(names::FILES, "start_walk", RuntimeFunction::FilesStartWalk),
    operation(names::FILES, "next_entry", RuntimeFunction::FilesNextEntry),
    operation(
        names::FILES,
        "start_watch",
        RuntimeFunction::FilesStartWatch,
    ),
    operation(
        names::FILES,
        "next_changes",
        RuntimeFunction::FilesNextChanges,
    ),
    operation(
        names::PROCESSES,
        "run_to_end",
        RuntimeFunction::ProcessesRun,
    ),
    operation(names::PROCESSES, "start", RuntimeFunction::ProcessesStart),
    operation(
        names::PROCESSES,
        "read_part",
        RuntimeFunction::ProcessesRead,
    ),
    operation(
        names::PROCESSES,
        "send_signal",
        RuntimeFunction::ProcessesSignal,
    ),
    operation(
        names::PROCESSES,
        "write_part",
        RuntimeFunction::ProcessesWrite,
    ),
    operation(
        names::PROCESSES,
        "close_input",
        RuntimeFunction::ProcessesEndInput,
    ),
    operation(
        names::PROCESSES,
        "wait_for_end",
        RuntimeFunction::ProcessesWait,
    ),
    operation(names::PROCESSES, "stop", RuntimeFunction::ProcessesStop),
    operation(names::TCP, "listen", RuntimeFunction::NetListen),
    operation(names::TCP, "accept_next", RuntimeFunction::NetAccept),
    operation(names::TCP, "open_plain", RuntimeFunction::NetConnect),
    operation(names::TCP, "open_tls", RuntimeFunction::NetConnectTls),
    operation(names::TCP, "read_some", RuntimeFunction::NetRead),
    operation(names::TCP, "write_all", RuntimeFunction::NetWrite),
    operation(names::TCP, "close_open", RuntimeFunction::NetClose),
    operation(names::TCP, "stop", RuntimeFunction::NetStop),
    operation(names::HTTP_SERVER, "listen_at", RuntimeFunction::HttpListen),
    operation(
        names::HTTP_SERVER,
        "next_request",
        RuntimeFunction::HttpNext,
    ),
    operation(
        names::HTTP_SERVER,
        "read_request",
        RuntimeFunction::HttpRead,
    ),
    operation(
        names::HTTP_SERVER,
        "send_answer",
        RuntimeFunction::HttpAnswer,
    ),
    operation(names::HTTP_SERVER, "stop_server", RuntimeFunction::HttpStop),
    operation(names::HTTP_STREAM, "next_part", RuntimeFunction::HttpRead),
    operation(names::HTTP_STREAM, "begin", RuntimeFunction::HttpBegin),
    operation(names::HTTP_STREAM, "send_part", RuntimeFunction::HttpWrite),
    operation(names::HTTP_STREAM, "finish", RuntimeFunction::HttpFinish),
    operation(names::HTTP_STREAM, "leave", RuntimeFunction::HttpLeave),
    operation(names::HTTP, "ask", RuntimeFunction::HttpAsk),
    operation(names::HTTP, "begin_call", RuntimeFunction::HttpBeginCall),
    operation(names::HTTP, "upload", RuntimeFunction::HttpWrite),
    operation(names::HTTP, "reply", RuntimeFunction::HttpReply),
    operation(names::HTTP, "drop_call", RuntimeFunction::HttpLeave),
    operation(names::HTTP, "download", RuntimeFunction::HttpRead),
    operation(names::HTTP, "drop_answer", RuntimeFunction::HttpClose),
    operation(names::POSTGRES, "open", RuntimeFunction::PostgresOpen),
    operation(
        names::POSTGRES,
        "run_query",
        RuntimeFunction::DatabaseRunQuery,
    ),
    operation(
        names::POSTGRES,
        "open_rows",
        RuntimeFunction::DatabaseOpenRows,
    ),
    operation(
        names::POSTGRES,
        "next_rows",
        RuntimeFunction::DatabaseNextRows,
    ),
    operation(
        names::POSTGRES,
        "close_rows",
        RuntimeFunction::DatabaseCloseRows,
    ),
    operation(
        names::POSTGRES,
        "copy_rows",
        RuntimeFunction::DatabaseCopyRows,
    ),
    operation(names::POSTGRES, "apply", RuntimeFunction::DatabaseApply),
    operation(names::POSTGRES, "begin", RuntimeFunction::DatabaseBegin),
    operation(names::POSTGRES, "commit", RuntimeFunction::DatabaseCommit),
    operation(names::POSTGRES, "finish", RuntimeFunction::DatabaseFinish),
    operation(names::POSTGRES, "close", RuntimeFunction::DatabaseClose),
    operation(
        names::POSTGRES,
        "create_test_database",
        RuntimeFunction::PostgresCreateTestDatabase,
    ),
    operation(
        names::POSTGRES,
        "open_test_database",
        RuntimeFunction::PostgresOpenTestDatabase,
    ),
    operation(
        names::POSTGRES,
        "remove_test_database",
        RuntimeFunction::PostgresRemoveTestDatabase,
    ),
    operation(
        names::POSTGRES,
        "start_listening",
        RuntimeFunction::PostgresStartListening,
    ),
    operation(
        names::POSTGRES,
        "next_notification",
        RuntimeFunction::PostgresNextNotification,
    ),
    operation(
        names::POSTGRES,
        "stop_listening",
        RuntimeFunction::PostgresStopListening,
    ),
    operation(names::SQLITE, "open", RuntimeFunction::SqliteOpen),
    operation(
        names::SQLITE,
        "run_query",
        RuntimeFunction::DatabaseRunQuery,
    ),
    operation(
        names::SQLITE,
        "open_rows",
        RuntimeFunction::DatabaseOpenRows,
    ),
    operation(
        names::SQLITE,
        "next_rows",
        RuntimeFunction::DatabaseNextRows,
    ),
    operation(
        names::SQLITE,
        "close_rows",
        RuntimeFunction::DatabaseCloseRows,
    ),
    operation(
        names::SQLITE,
        "copy_rows",
        RuntimeFunction::DatabaseCopyRows,
    ),
    operation(names::SQLITE, "apply", RuntimeFunction::DatabaseApply),
    operation(names::SQLITE, "begin", RuntimeFunction::DatabaseBegin),
    operation(names::SQLITE, "commit", RuntimeFunction::DatabaseCommit),
    operation(names::SQLITE, "finish", RuntimeFunction::DatabaseFinish),
    operation(names::SQLITE, "close", RuntimeFunction::DatabaseClose),
    operation(names::GRPC, "listen", RuntimeFunction::GrpcListen),
    operation(names::GRPC, "next", RuntimeFunction::GrpcNext),
    operation(names::GRPC, "stop", RuntimeFunction::GrpcStopServer),
    operation(names::GRPC, "open", RuntimeFunction::GrpcOpen),
    operation(names::GRPC, "ended", RuntimeFunction::GrpcEnded),
    operation(names::KAFKA, "open", RuntimeFunction::KafkaOpen),
    operation(names::KAFKA, "keep", RuntimeFunction::KafkaKeep),
    operation(names::KAFKA, "join", RuntimeFunction::KafkaJoin),
    operation(names::KAFKA, "next", RuntimeFunction::KafkaNext),
    operation(names::KAFKA, "next_batch", RuntimeFunction::KafkaNextBatch),
    operation(names::KAFKA, "done", RuntimeFunction::KafkaDone),
    operation(names::KAFKA, "again", RuntimeFunction::KafkaAgain),
    operation(names::KAFKA, "age", RuntimeFunction::KafkaAge),
    operation(names::KAFKA, "leave", RuntimeFunction::KafkaLeave),
    operation(
        names::KAFKA,
        "open_reader",
        RuntimeFunction::KafkaOpenReader,
    ),
    operation(names::KAFKA, "next_read", RuntimeFunction::KafkaNextRead),
    operation(
        names::KAFKA,
        "close_reader",
        RuntimeFunction::KafkaCloseReader,
    ),
    operation(names::KAFKA, "say", RuntimeFunction::KafkaSay),
    operation(
        names::KAFKA,
        "take_notices",
        RuntimeFunction::KafkaTakeNotices,
    ),
    operation(
        names::KAFKA,
        "next_notice",
        RuntimeFunction::KafkaNextNotice,
    ),
    operation(names::KAFKA, "trouble", RuntimeFunction::KafkaTrouble),
    operation(names::KAFKA, "lag", RuntimeFunction::KafkaLag),
    operation(names::KAFKA, "changes", RuntimeFunction::KafkaChanges),
    operation(names::KAFKA, "close", RuntimeFunction::KafkaClose),
];

/// The effects of the system that the native target has.
const SYSTEM_EFFECTS: &[Known] = &[
    names::CONSOLE,
    names::INSPECT,
    names::ENV,
    names::CLOCK,
    names::RANDOM,
    names::FILES,
    names::PROCESSES,
    names::TCP,
    names::HTTP_SERVER,
    names::HTTP_STREAM,
    names::HTTP,
    names::POSTGRES,
    names::SQLITE,
    names::GRPC,
    names::KAFKA,
];

/// Whether the native target has an effect of the system with this name.
pub(crate) fn is_system_effect(name: &str) -> bool {
    SYSTEM_EFFECTS.iter().any(|known| known.name == name)
}

/// The function of the runtime library for an operation of a system effect, if there is one.
pub(crate) fn runtime(effect: &str, operation: &str) -> Option<RuntimeFunction> {
    SYSTEM_OPERATIONS
        .iter()
        .find(|known| known.effect.name == effect && known.name == operation)
        .map(|known| known.runtime)
}

/// The operations that the runtime library does, by the names that the standard library has for
/// them, so that a test finds one that has another name there.
pub fn system_operations() -> impl Iterator<Item = (Known, &'static str)> {
    let known = SYSTEM_OPERATIONS.iter();
    known.map(|operation| (operation.effect, operation.name))
}
