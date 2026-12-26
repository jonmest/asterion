//! The records of the library that the runtime makes itself. It writes their fields one after the other, so a field
//! that is new in the library has to be new in the runtime too: a program would read what lies behind the record.

use std::path::Path;

use crate::files::folder;

/// A record or a variant with names, the file that declares it, its fields, and what makes it in `compiler/runtime`.
struct Made {
    file: &'static str,
    name: &'static str,
    fields: &'static [&'static str],
    maker: &'static str,
}

const fn made(
    file: &'static str,
    name: &'static str,
    fields: &'static [&'static str],
    maker: &'static str,
) -> Made {
    Made {
        file,
        name,
        fields,
        maker,
    }
}

const RECORDS: [Made; 35] = [
    made(
        "database/cell",
        "Column",
        &["name", "kind"],
        "`object` in database/values.rs",
    ),
    made(
        "database/answer",
        "Rows",
        &["columns", "rows", "count", "waited"],
        "`object` in database/values.rs",
    ),
    made(
        "database/error",
        "Violated",
        &["constraint", "name", "table", "message"],
        "`failure` in database/problems.rs",
    ),
    made(
        "database/error",
        "Rejected",
        &["code", "message"],
        "`failure` in database/problems.rs",
    ),
    made(
        "database/error",
        "BadMigration",
        &["name", "problem"],
        "`failure` in database/problems.rs",
    ),
    made(
        "database/handles",
        "OpenRows",
        &["number", "held"],
        "`keep` in database/opened.rs",
    ),
    made(
        "database/handles",
        "Transaction",
        &["number", "held", "waited"],
        "`keep` in database/opened.rs",
    ),
    made(
        "database/postgres",
        "Notifications",
        &["number", "held"],
        "`keep` in database/opened.rs",
    ),
    made(
        "database/postgres",
        "PostgresPool",
        &["number", "held"],
        "`keep` in database/opened.rs",
    ),
    made(
        "database/sqlite",
        "SqlitePool",
        &["number", "held"],
        "`keep` in database/opened.rs",
    ),
    made(
        "net/grpc/inner/link",
        "End",
        &["code", "message", "trailers", "repeatable"],
        "`came` in grpc/shapes.rs",
    ),
    made(
        "net/grpc/network",
        "Arrived",
        &[
            "link", "method", "headers", "limit", "address", "name", "is_small",
        ],
        "`arrived` in grpc/shapes.rs",
    ),
    made(
        "net/grpc/network",
        "Server",
        &["number", "address", "held"],
        "`server` in grpc/shapes.rs",
    ),
    made(
        "net/grpc/status",
        "Status",
        &[
            "code",
            "message",
            "details",
            "trailers",
            "repeatable",
            "cause",
        ],
        "`failure` in grpc/shapes.rs",
    ),
    made(
        "net/http/arrival",
        "Arrival",
        &[
            "number",
            "address",
            "certificate",
            "most_bytes",
            "added",
            "held",
        ],
        "`arrived_request` in http/shapes.rs",
    ),
    made(
        "net/http/headers",
        "Header",
        &["name", "value"],
        "`header` in http/shapes.rs",
    ),
    made(
        "net/http/open",
        "HttpOpen",
        &["number", "status", "headers", "address", "held"],
        "`open` in http/shapes.rs",
    ),
    made(
        "net/http/request",
        "Request",
        &[
            "method", "url", "headers", "body", "params", "route", "arrival",
        ],
        "`arrived_request` in http/shapes.rs",
    ),
    made(
        "net/http/response",
        "HttpError",
        &["url", "problem", "repeatable"],
        "`failure` in http/problems.rs",
    ),
    made(
        "net/http/response",
        "Response",
        &["status", "headers", "body", "url", "cause"],
        "`failed` in http/server/requests.rs",
    ),
    made(
        "net/kafka/message",
        "KafkaHeader",
        &["name", "value"],
        "`object` in kafka/messages.rs",
    ),
    made(
        "net/kafka/operations",
        "KafkaMember",
        &["number", "group"],
        "`join` in kafka/operations/members.rs",
    ),
    made(
        "net/kafka/operations",
        "KafkaNotice",
        &["level", "about", "text", "group", "topic", "message"],
        "`notice_object` in kafka/messages.rs",
    ),
    made(
        "net/kafka/received",
        "KafkaPlace",
        &["topic", "partition", "offset"],
        "`object` in kafka/messages.rs",
    ),
    made(
        "net/kafka/received",
        "Received",
        &["place", "time", "key", "value", "headers"],
        "`object` in kafka/messages.rs",
    ),
    made(
        "net/tcp",
        "Listener",
        &["number", "address", "held"],
        "`listening` in io/net/listeners.rs",
    ),
    made(
        "net/tcp",
        "TcpError",
        &["address", "problem"],
        "`error` in io/results.rs",
    ),
    made(
        "net/tcp",
        "TcpOpen",
        &["number", "peer", "held"],
        "`kept` in io/net/connections.rs",
    ),
    made(
        "observe/inspect",
        "DatabaseUsage",
        &["address", "connections", "busy", "waiting", "most"],
        "`pool` in inspect/numbers.rs",
    ),
    made(
        "observe/inspect",
        "Usage",
        &[
            "memory",
            "tasks",
            "threads",
            "busy",
            "files",
            "connections",
            "databases",
        ],
        "`numbers` in inspect/numbers.rs",
    ),
    made(
        "system/files/kinds",
        "FileError",
        &["path", "tried", "problem"],
        "`object` in io/files/problems.rs",
    ),
    made(
        "system/files/kinds",
        "FileInfo",
        &[
            "kind",
            "size",
            "changed",
            "read",
            "created",
            "permissions",
            "user",
            "group",
            "links",
            "id",
        ],
        "`object` in io/files/facts.rs",
    ),
    made(
        "system/processes/problem",
        "ProcessError",
        &["program", "problem"],
        "`error` in io/results.rs",
    ),
    made(
        "system/processes/problem",
        "Finished",
        &["exit", "output", "errors"],
        "`finished_object` in io/processes/operations.rs",
    ),
    made(
        "time/error",
        "TimeError",
        &["text", "form", "problem"],
        "`not_read` in io/machine/clock.rs",
    ),
];

/// The names of the fields that a file declares for a record or for a variant with names.
fn declared(text: &str, name: &str) -> Option<Vec<String>> {
    let starts = [format!("type {name} = {{"), format!("| {name} {{")];
    let start = starts
        .iter()
        .find_map(|start| text.find(start.as_str()).map(|at| at + start.len()))?;
    let body: String = text.get(start..)?.split('}').next()?.to_owned();
    let without_comments = body
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"));
    let fields = without_comments
        .flat_map(|line| line.split(", "))
        .filter_map(|field| Some(field.split_once(':')?.0.trim().to_owned()));
    Some(fields.collect())
}

#[test]
fn a_record_that_the_runtime_makes_has_the_fields_of_the_library() {
    let library = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../stdlib/src");
    let mut wrong = Vec::new();
    for Made {
        file,
        name,
        fields,
        maker,
    } in RECORDS
    {
        let bytes = folder::read(&library.join(file).with_extension("ast"));
        let text = String::from_utf8(bytes).unwrap();
        let found = declared(&text, name).unwrap_or_default();
        if found != fields {
            wrong.push(format!(
                "`{name}` of {file} has the fields {found:?}, and this test {fields:?}: change {maker} as well"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
