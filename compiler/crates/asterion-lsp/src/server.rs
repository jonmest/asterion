//! The server: one thread that reads a message, handles it, and writes the answers.
//!
//! A change only marks its package. The package is analyzed when no other message has arrived
//! yet, or before a request about it is answered, so that several changes in a row are analyzed
//! once, for the latest text.

use std::io::{self, Read, Write};

use asterion_compile::Library;
use serde_json::{Value, json};

use crate::answers;
use crate::decode::{self, At, Incoming, Notification, Problem, Request, RequestId};
use crate::host::Host;
use crate::reply::{self, Failure};
use crate::text::Encoding;
use crate::wire::{self, Frame, Reader};
use crate::workspace::{Publication, Workspace};

/// How the server ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ending {
    /// With `exit` after `shutdown`, as the protocol wants.
    Asked,
    /// With `exit` before `shutdown`, or because the input ended.
    Abrupt,
}

/// Where the server is in the protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Before `initialize`.
    Starting,
    Running,
    /// After `shutdown`, when only `exit` is expected.
    ShutDown,
}

/// The state of the server.
struct Server<'run, W, H> {
    output: &'run mut W,
    host: &'run mut H,
    library: &'run Library,
    phase: Phase,
    encoding: Encoding,
    workspace: Workspace,
}

/// Answers the messages on `input` on `output` until `exit`, or until the input ends. Nothing
/// else is written to `output`.
///
/// # Errors
/// If `input` cannot be read, or `output` cannot be written.
pub fn serve(
    input: impl Read,
    output: &mut impl Write,
    host: &mut impl Host,
    library: &Library,
) -> io::Result<Ending> {
    let mut reader = Reader::new(input);
    let mut server = Server {
        output,
        host,
        library,
        phase: Phase::Starting,
        encoding: Encoding::Utf16,
        workspace: Workspace::default(),
    };
    loop {
        let incoming = match reader.next()? {
            Frame::Message(bytes) => decode::decode(&bytes),
            Frame::Broken => {
                server.send(&reply::log(
                    "a message without `Content-Length` was skipped",
                ))?;
                continue;
            }
            Frame::End => return Ok(Ending::Abrupt),
        };
        if let Some(ending) = server.handle(incoming)? {
            return Ok(ending);
        }
        if !reader.has_waiting() {
            server.refresh()?;
        }
    }
}

impl<W: Write, H: Host> Server<'_, W, H> {
    fn handle(&mut self, incoming: Incoming) -> io::Result<Option<Ending>> {
        match incoming {
            Incoming::Request { id, request } => self.request(&id, request)?,
            Incoming::Notification(notification) => return self.notification(notification),
            Incoming::Unknown { id } => {
                let message = "the server does not offer this method";
                self.send(&reply::failure(Some(&id), Failure::MethodNotFound, message))?;
            }
            Incoming::Invalid { id, problem } => {
                let (failure, message) = match problem {
                    Problem::NotJson => (Failure::ParseError, "the message is not JSON"),
                    Problem::NotMessage => (Failure::InvalidRequest, "the message is no request"),
                    Problem::Parameters => (Failure::InvalidParams, "the parameters are wrong"),
                };
                self.send(&reply::failure(id.as_ref(), failure, message))?;
            }
            Incoming::Ignored => {}
        }
        Ok(None)
    }

    fn notification(&mut self, notification: Notification) -> io::Result<Option<Ending>> {
        if notification == Notification::Exit {
            let ending = match self.phase {
                Phase::ShutDown => Ending::Asked,
                Phase::Starting | Phase::Running => Ending::Abrupt,
            };
            return Ok(Some(ending));
        }
        // Documents before `initialize` or after `shutdown` are ignored.
        if self.phase != Phase::Running {
            return Ok(None);
        }
        match notification {
            Notification::Initialized | Notification::Exit => {}
            Notification::Opened { uri, text } => self.workspace.open(uri, text, self.host),
            Notification::Changed { uri, changes } => {
                self.workspace.change(&uri, changes, self.encoding);
            }
            Notification::Closed { uri } => {
                let cleared = self.workspace.close(&uri);
                self.publish(cleared)?;
            }
            Notification::Saved { uri } => self.workspace.save(&uri),
        }
        Ok(None)
    }

    fn request(&mut self, id: &RequestId, request: Request) -> io::Result<()> {
        let refused = match (self.phase, &request) {
            (Phase::Starting, Request::Initialize { .. }) => None,
            (Phase::Starting, _) => {
                Some((Failure::ServerNotInitialized, "`initialize` comes first"))
            }
            (Phase::Running | Phase::ShutDown, Request::Initialize { .. }) => {
                Some((Failure::InvalidRequest, "the server is already initialized"))
            }
            (Phase::Running, _) => None,
            (Phase::ShutDown, _) => Some((Failure::InvalidRequest, "the server is shut down")),
        };
        if let Some((failure, message)) = refused {
            return self.send(&reply::failure(Some(id), failure, message));
        }
        let result = match request {
            Request::Initialize { encoding } => {
                self.phase = Phase::Running;
                self.encoding = encoding;
                capabilities(encoding)
            }
            Request::Shutdown => {
                self.phase = Phase::ShutDown;
                Value::Null
            }
            Request::Hover(at) => self.about(&at, Question::Hover)?,
            Request::Definition(at) => self.about(&at, Question::Definition)?,
            Request::Symbols { uri } => {
                self.refresh()?;
                let analyzed = self.workspace.analyzed(&uri);
                analyzed.map_or(Value::Null, |analyzed| {
                    answers::symbols(&analyzed, self.encoding)
                })
            }
            Request::Formatting { uri } => self.format(&uri)?,
        };
        self.send(&reply::response(id, &result))
    }

    /// The answer to a question about a place, after the changes before it are analyzed.
    fn about(&mut self, at: &At, question: Question) -> io::Result<Value> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(&at.uri) else {
            return Ok(Value::Null);
        };
        Ok(match question {
            Question::Hover => answers::hover(&analyzed, at.position, self.encoding),
            Question::Definition => {
                answers::definition(&self.workspace, &analyzed, at.position, self.encoding)
            }
        })
    }

    fn format(&mut self, uri: &str) -> io::Result<Value> {
        let Some(text) = self.workspace.text(uri) else {
            return Ok(Value::Null);
        };
        if let Some(edits) = answers::formatting(text, self.encoding) {
            return Ok(edits);
        }
        let message = format!("{uri} was not formatted, because it does not parse");
        self.send(&reply::log(&message))?;
        Ok(Value::Null)
    }

    /// Analyses the packages of changed documents, and sends their diagnostics.
    fn refresh(&mut self) -> io::Result<()> {
        if !self.workspace.has_changes() {
            return Ok(());
        }
        let publications = self
            .workspace
            .refresh(self.host, self.library, self.encoding);
        self.publish(publications)
    }

    fn publish(&mut self, publications: Vec<Publication>) -> io::Result<()> {
        for publication in publications {
            let params = json!({ "uri": publication.uri, "diagnostics": publication.diagnostics });
            self.send(&reply::notification(
                "textDocument/publishDiagnostics",
                &params,
            ))?;
        }
        Ok(())
    }

    fn send(&mut self, message: &str) -> io::Result<()> {
        wire::write(self.output, message)
    }
}

/// What is asked about a place.
#[derive(Clone, Copy)]
enum Question {
    Hover,
    Definition,
}

/// What the server can do. It says only what works.
fn capabilities(encoding: Encoding) -> Value {
    json!({
        "capabilities": {
            "positionEncoding": encoding.name(),
            // The whole text with each change.
            "textDocumentSync": { "openClose": true, "change": 1, "save": { "includeText": false } },
            "hoverProvider": true,
            "definitionProvider": true,
            "documentSymbolProvider": true,
            "documentFormattingProvider": true,
        },
        "serverInfo": { "name": "asterion", "version": env!("CARGO_PKG_VERSION") },
    })
}
