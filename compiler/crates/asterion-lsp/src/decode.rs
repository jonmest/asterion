//! The messages that the server understands, read from JSON. Only this file looks into JSON that
//! came from the editor.

use serde_json::{Map, Value};

use crate::requests::rename::FilesOfEditor;
use crate::text::{Encoding, Position, Range};

/// The number or text that a request is answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RequestId {
    Number(i64),
    Text(String),
}

/// A message from the editor.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Incoming {
    Request {
        id: RequestId,
        request: Request,
    },
    Notification(Notification),
    /// A request that the server does not know.
    Unknown {
        id: RequestId,
    },
    /// A message that cannot be understood. A request among them gets an error.
    Invalid {
        id: Option<RequestId>,
        problem: Problem,
    },
    /// An answer to a request of the server, which sends none, or a notification that the server
    /// does not need.
    Ignored,
}

/// Why a message cannot be understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Problem {
    /// It is not JSON.
    NotJson,
    /// It is JSON, but not a message.
    NotMessage,
    /// The parameters of a request lack something.
    Parameters,
}

/// A request that the server answers.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Request {
    Initialize {
        client: Client,
    },
    Shutdown,
    Hover(At),
    Definition(At),
    Completion(At),
    Signature(At),
    Symbols {
        uri: String,
    },
    Formatting {
        uri: String,
    },
    CodeAction {
        uri: String,
        range: Range,
    },
    References {
        at: At,
        declarations: Declarations,
    },
    Highlight(At),
    Implementation(At),
    PrepareRename(At),
    Rename {
        at: At,
        new_name: String,
    },
    Inlay {
        uri: String,
        range: Option<Range>,
    },
    Folding {
        uri: String,
    },
    WorkspaceSymbols {
        query: String,
    },
    SemanticTokens {
        uri: String,
    },
    /// Files or folders are about to get other paths.
    FilesRenamed {
        files: Vec<RenamedFile>,
    },
}

/// What the editor can do, as `initialize` says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Client {
    pub(crate) encoding: Encoding,
    /// Whether an edit can rename files.
    pub(crate) files: FilesOfEditor,
    /// Whether it can watch files for the server.
    pub(crate) watcher: Watcher,
}

/// Whether the editor says when files change on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watcher {
    /// It does if the server asks for it.
    Offered,
    Missing,
}

/// The addresses of a file or folder before and after it gets another path.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct RenamedFile {
    pub(crate) old: String,
    pub(crate) new: String,
}

/// Whether `textDocument/references` includes the declaration of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Declarations {
    /// Include the declaration.
    Included,
    /// Only uses.
    Excluded,
}

/// A place in a document.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct At {
    pub(crate) uri: String,
    pub(crate) position: Position,
}

/// A notification that the server acts on.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Notification {
    Initialized,
    Exit,
    Opened {
        uri: String,
        text: String,
    },
    Changed {
        uri: String,
        changes: Vec<Change>,
    },
    Closed {
        uri: String,
    },
    Saved {
        uri: String,
    },
    /// Files changed on the disk.
    FilesChanged {
        uris: Vec<String>,
    },
}

/// A change of a document: its whole text, or the text of a range.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub(crate) range: Option<Range>,
    pub(crate) text: String,
}

/// Reads a message.
pub(crate) fn decode(bytes: &[u8]) -> Incoming {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return invalid(None, Problem::NotJson);
    };
    let Some(message) = value.as_object() else {
        return invalid(None, Problem::NotMessage);
    };
    let id = message.get("id").and_then(request_id);
    let has_id = message.get("id").is_some_and(|id| !id.is_null());
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        if has_id && (message.contains_key("result") || message.contains_key("error")) {
            return Incoming::Ignored;
        }
        return invalid(id, Problem::NotMessage);
    };
    let empty = Value::Object(Map::new());
    let params = message.get("params").unwrap_or(&empty);
    match id {
        Some(id) => request(id, method, params),
        None if has_id => invalid(None, Problem::NotMessage),
        None => notification(method, params).map_or(Incoming::Ignored, Incoming::Notification),
    }
}

fn invalid(id: Option<RequestId>, problem: Problem) -> Incoming {
    Incoming::Invalid { id, problem }
}

fn request_id(value: &Value) -> Option<RequestId> {
    match value {
        Value::Number(number) => number.as_i64().map(RequestId::Number),
        Value::String(text) => Some(RequestId::Text(text.clone())),
        Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => None,
    }
}

fn request(id: RequestId, method: &str, params: &Value) -> Incoming {
    let request = match method {
        "initialize" => Some(Request::Initialize {
            client: client(params),
        }),
        "shutdown" => Some(Request::Shutdown),
        "textDocument/hover" => at(params).map(Request::Hover),
        "textDocument/definition" => at(params).map(Request::Definition),
        "textDocument/completion" => at(params).map(Request::Completion),
        "textDocument/signatureHelp" => at(params).map(Request::Signature),
        "textDocument/documentSymbol" => document(params).map(|uri| Request::Symbols { uri }),
        "textDocument/references" => references(params),
        "textDocument/documentHighlight" => at(params).map(Request::Highlight),
        "textDocument/implementation" => at(params).map(Request::Implementation),
        "workspace/willRenameFiles" => renamed(params),
        "textDocument/prepareRename" => at(params).map(Request::PrepareRename),
        "textDocument/rename" => rename(params),
        "textDocument/inlayHint" => document(params).map(|uri| Request::Inlay {
            uri,
            range: params.get("range").and_then(range_value),
        }),
        "textDocument/foldingRange" => document(params).map(|uri| Request::Folding { uri }),
        "workspace/symbol" => Some(Request::WorkspaceSymbols {
            query: text(params.get("query")).unwrap_or_default(),
        }),
        "textDocument/semanticTokens/full" => {
            document(params).map(|uri| Request::SemanticTokens { uri })
        }
        "textDocument/formatting" => document(params).map(|uri| Request::Formatting { uri }),
        "textDocument/codeAction" => {
            selection(params).map(|(uri, range)| Request::CodeAction { uri, range })
        }
        _ => return Incoming::Unknown { id },
    };
    match request {
        Some(request) => Incoming::Request { id, request },
        None => invalid(Some(id), Problem::Parameters),
    }
}

fn rename(params: &Value) -> Option<Request> {
    let at = at(params)?;
    let new_name = text(params.get("newName"))?;
    Some(Request::Rename { at, new_name })
}

fn references(params: &Value) -> Option<Request> {
    let at = at(params)?;
    let declarations = match params
        .pointer("/context/includeDeclaration")
        .and_then(Value::as_bool)
    {
        Some(false) => Declarations::Excluded,
        Some(true) | None => Declarations::Included,
    };
    Some(Request::References { at, declarations })
}

fn notification(method: &str, params: &Value) -> Option<Notification> {
    match method {
        "initialized" => Some(Notification::Initialized),
        "exit" => Some(Notification::Exit),
        "textDocument/didOpen" => {
            let document = params.get("textDocument")?;
            Some(Notification::Opened {
                uri: text(document.get("uri"))?,
                text: text(document.get("text"))?,
            })
        }
        "textDocument/didChange" => {
            let changes = params.get("contentChanges")?.as_array()?;
            let changes = changes.iter().map(change).collect::<Option<_>>()?;
            Some(Notification::Changed {
                uri: document(params)?,
                changes,
            })
        }
        "textDocument/didClose" => Some(Notification::Closed {
            uri: document(params)?,
        }),
        "textDocument/didSave" => Some(Notification::Saved {
            uri: document(params)?,
        }),
        "workspace/didChangeWatchedFiles" => {
            let changes = params.get("changes")?.as_array()?;
            let uris = changes.iter().filter_map(|change| text(change.get("uri")));
            Some(Notification::FilesChanged {
                uris: uris.collect(),
            })
        }
        _ => None,
    }
}

fn change(value: &Value) -> Option<Change> {
    let range = match value.get("range") {
        Some(range) => Some(range_value(range)?),
        None => None,
    };
    Some(Change {
        range,
        text: text(value.get("text"))?,
    })
}

fn selection(params: &Value) -> Option<(String, Range)> {
    Some((document(params)?, range_value(params.get("range")?)?))
}

fn range_value(value: &Value) -> Option<Range> {
    Some(Range {
        start: position(value.get("start")?)?,
        end: position(value.get("end")?)?,
    })
}

fn renamed(params: &Value) -> Option<Request> {
    let files = params.get("files")?.as_array()?.iter().map(|file| {
        Some(RenamedFile {
            old: text(file.get("oldUri"))?,
            new: text(file.get("newUri"))?,
        })
    });
    Some(Request::FilesRenamed {
        files: files.collect::<Option<_>>()?,
    })
}

fn client(params: &Value) -> Client {
    let edits = params.pointer("/capabilities/workspace/workspaceEdit");
    let operations = edits.and_then(|edits| edits.get("resourceOperations"));
    let mut operations = operations.and_then(Value::as_array).into_iter().flatten();
    let watching = "/capabilities/workspace/didChangeWatchedFiles/dynamicRegistration";
    let watching = params.pointer(watching).and_then(Value::as_bool);
    Client {
        encoding: encoding(params),
        files: if operations.any(|operation| operation == "rename") {
            FilesOfEditor::Renamed
        } else {
            FilesOfEditor::Fixed
        },
        watcher: if watching == Some(true) {
            Watcher::Offered
        } else {
            Watcher::Missing
        },
    }
}

/// UTF-8 if the editor offers it, as it is what the compiler counts.
fn encoding(params: &Value) -> Encoding {
    let offered = params.pointer("/capabilities/general/positionEncodings");
    let offered = offered.and_then(Value::as_array).into_iter().flatten();
    let mut offered = offered.filter_map(Value::as_str);
    if offered.any(|name| name == Encoding::Utf8.name()) {
        Encoding::Utf8
    } else {
        Encoding::Utf16
    }
}

fn document(params: &Value) -> Option<String> {
    text(params.get("textDocument")?.get("uri"))
}

fn at(params: &Value) -> Option<At> {
    Some(At {
        uri: document(params)?,
        position: position(params.get("position")?)?,
    })
}

fn position(value: &Value) -> Option<Position> {
    let number = |name| {
        let number = value.get(name)?.as_u64()?;
        u32::try_from(number).ok()
    };
    Some(Position {
        line: number("line")?,
        character: number("character")?,
    })
}

fn text(value: Option<&Value>) -> Option<String> {
    value?.as_str().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{
        Client, FilesOfEditor, Incoming, Notification, Problem, Request, RequestId, Watcher, decode,
    };
    use crate::text::Encoding;

    #[test]
    fn requests_and_notifications_are_told_apart() {
        let initialize = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":
            {"capabilities":{"general":{"positionEncodings":["utf-16","utf-8"]}}}}"#;
        assert_eq!(
            decode(initialize.as_bytes()),
            Incoming::Request {
                id: RequestId::Number(1),
                request: Request::Initialize {
                    client: Client {
                        encoding: Encoding::Utf8,
                        files: FilesOfEditor::Fixed,
                        watcher: Watcher::Missing,
                    }
                }
            }
        );
        let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;
        assert_eq!(
            decode(exit.as_bytes()),
            Incoming::Notification(Notification::Exit)
        );
        let unknown = r#"{"jsonrpc":"2.0","id":"a","method":"textDocument/unknown","params":{}}"#;
        assert_eq!(
            decode(unknown.as_bytes()),
            Incoming::Unknown {
                id: RequestId::Text("a".to_owned())
            }
        );
    }

    #[test]
    fn broken_messages_are_named() {
        let problem = |text: &str| match decode(text.as_bytes()) {
            Incoming::Invalid { problem, .. } => Some(problem),
            Incoming::Request { .. }
            | Incoming::Notification(_)
            | Incoming::Unknown { .. }
            | Incoming::Ignored => None,
        };
        assert_eq!(problem("{"), Some(Problem::NotJson));
        assert_eq!(problem("[1]"), Some(Problem::NotMessage));
        assert_eq!(problem(r#"{"id":2}"#), Some(Problem::NotMessage));
        let hover = r#"{"id":3,"method":"textDocument/hover","params":{"position":{"line":-1}}}"#;
        assert_eq!(problem(hover), Some(Problem::Parameters));
        assert_eq!(
            problem(r#"{"method":"$/cancelRequest","params":{"id":3}}"#),
            None
        );
    }
}
