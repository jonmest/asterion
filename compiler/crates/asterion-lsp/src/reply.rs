//! The messages that the server sends, written as JSON.

use serde_json::{Value, json};

use crate::decode::RequestId;
use crate::text::{Position, Range};

/// Why a request failed, with the numbers that JSON-RPC and the protocol give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The message is not JSON.
    ParseError,
    /// The message is JSON, but not a request.
    InvalidRequest,
    /// The server does not know the method.
    MethodNotFound,
    /// The parameters lack something.
    InvalidParams,
    /// A request came before `initialize`.
    ServerNotInitialized,
    /// A request failed for a reason that its message says.
    RequestFailed,
}

impl Failure {
    fn code(self) -> i64 {
        match self {
            Self::ParseError => -32700,
            Self::InvalidRequest => -32600,
            Self::MethodNotFound => -32601,
            Self::InvalidParams => -32602,
            Self::ServerNotInitialized => -32002,
            Self::RequestFailed => -32803,
        }
    }
}

/// The answer to a request.
pub(crate) fn response(id: &RequestId, result: &Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id_value(Some(id)), "result": result }).to_string()
}

/// The answer to a request that failed. A message whose number could not be read gets `null`.
pub(crate) fn failure(id: Option<&RequestId>, failure: Failure, message: &str) -> String {
    let error = json!({ "code": failure.code(), "message": message });
    json!({ "jsonrpc": "2.0", "id": id_value(id), "error": error }).to_string()
}

/// A notification of the server.
pub(crate) fn notification(method: &str, params: &Value) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string()
}

/// A request of the server, whose answer says nothing.
pub(crate) fn request(id: &str, method: &str, params: &Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }).to_string()
}

/// A line for the log of the editor (`window/logMessage`).
pub(crate) fn log(message: &str) -> String {
    // 3 is the type of an information.
    notification(
        "window/logMessage",
        &json!({ "type": 3, "message": message }),
    )
}

fn id_value(id: Option<&RequestId>) -> Value {
    match id {
        Some(RequestId::Number(number)) => json!(number),
        Some(RequestId::Text(text)) => json!(text),
        None => Value::Null,
    }
}

pub(crate) fn position(position: Position) -> Value {
    json!({ "line": position.line, "character": position.character })
}

pub(crate) fn range(range: Range) -> Value {
    json!({ "start": position(range.start), "end": position(range.end) })
}
