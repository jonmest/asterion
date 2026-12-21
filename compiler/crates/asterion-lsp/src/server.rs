//! The server: one thread that reads a message, handles it, and writes the answers.
//!
//! A change only marks its package. The package is analyzed when no other message has arrived
//! yet, or before a request about it is answered, so that several changes in a row are analyzed
//! once, for the latest text.

use std::io::{self, Read, Write};
use std::path::Path;

use asterion_compile::Library;
use serde_json::{Value, json};

use crate::answers;
use crate::decode::{self, At, Declarations, Incoming, Notification, Problem, Request, RequestId};
use crate::host::Host;
use crate::reply::{self, Failure};
use crate::requests;
use crate::text::{self, Encoding, Range};
use crate::typing::{completion, signature};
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
        if let Request::PrepareRename(at) = &request {
            return self.prepare_rename(id, at);
        }
        if let Request::Rename { at, new_name } = &request {
            return self.rename(id, at, new_name);
        }
        let result = match request {
            Request::Initialize { encoding } => {
                self.phase = Phase::Running;
                self.encoding = encoding;
                let folder = self.host.library_folder();
                self.workspace.library = folder.map(|folder| self.host.real_path(&folder));
                requests::capabilities::answer(encoding)
            }
            Request::Shutdown => {
                self.phase = Phase::ShutDown;
                Value::Null
            }
            Request::Hover(at) => self.about(&at, Question::Hover)?,
            Request::Definition(at) => self.about(&at, Question::Definition)?,
            Request::Completion(at) => self.complete(&at)?,
            Request::Signature(at) => self.signature(&at)?,
            Request::Symbols { uri } => {
                self.refresh()?;
                let analyzed = self.workspace.analyzed(&uri);
                analyzed.map_or(Value::Null, |analyzed| {
                    answers::symbols(&analyzed, self.encoding)
                })
            }
            Request::Formatting { uri } => self.format(&uri)?,
            Request::CodeAction { uri, range } => self.code_actions(&uri, range)?,
            Request::References { at, declarations } => self.references(&at, declarations)?,
            Request::Highlight(at) => self.about(&at, Question::Highlight)?,
            Request::Inlay { uri, range } => self.inlays(&uri, range)?,
            Request::Folding { uri } => self.folding(&uri),
            Request::WorkspaceSymbols { query } => self.workspace_symbols(&query)?,
            Request::SemanticTokens { uri } => self.semantic_tokens(&uri)?,
            Request::PrepareRename(_) | Request::Rename { .. } => Value::Null,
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
                let asked = answers::Asked {
                    analyzed: &analyzed,
                    position: at.position,
                    encoding: self.encoding,
                };
                answers::definition(&self.workspace, self.library, &asked)
            }
            Question::Highlight => {
                requests::names::highlight(&analyzed, at.position, self.encoding)
            }
        })
    }

    /// The answer to `textDocument/completion`. The analyses that there are answer it, also if a
    /// change came after them. If none of them knows the code before the place, the changes are
    /// analyzed; if that does not help either, as for `model.title.` where `model.title` is not
    /// checked, the text without the dot is analyzed, which is not kept.
    fn complete(&mut self, at: &At) -> io::Result<Value> {
        if self.workspace.analyzed(&at.uri).is_none() {
            self.refresh()?;
        }
        let Some(text) = self.workspace.text(&at.uri).map(str::to_owned) else {
            return Ok(Value::Null);
        };
        let question = completion::Question::new(&text, at.position, self.encoding);
        let mut found = question.candidates(&self.workspace.analyses(&at.uri), self.library, &text);
        if found.is_none() && self.workspace.has_changes() {
            self.refresh()?;
            let analyses = self.workspace.analyses(&at.uri);
            found = question.candidates(&analyses, self.library, &text);
        }
        if found.is_none()
            && let Some(complete) = question.without_member(&text)
            && let Some(compilation) =
                self.workspace
                    .analyze_instead(&at.uri, complete, self.host, self.library)
        {
            let analyzed = self.workspace.find(&at.uri, &compilation);
            found = question.candidates(analyzed.as_slice(), self.library, &text);
        }
        Ok(question.answer(&found.unwrap_or_default()))
    }

    /// The answer to `textDocument/signatureHelp`, from the analyses that there are as for
    /// completion, or after the changes are analyzed if none of them knows the function.
    fn signature(&mut self, at: &At) -> io::Result<Value> {
        if self.workspace.analyzed(&at.uri).is_none() {
            self.refresh()?;
        }
        let Some(text) = self.workspace.text(&at.uri).map(str::to_owned) else {
            return Ok(Value::Null);
        };
        let Some(call) = signature::Call::find(&text, at.position, self.encoding) else {
            return Ok(Value::Null);
        };
        let mut called = call.called(&self.workspace.analyses(&at.uri), self.library, &text);
        if called.is_none() && self.workspace.has_changes() {
            self.refresh()?;
            called = call.called(&self.workspace.analyses(&at.uri), self.library, &text);
        }
        Ok(called.map_or(Value::Null, |called| call.answer(&called)))
    }

    /// The answer to `textDocument/codeAction`: quick fixes for the hints that the range touches.
    fn code_actions(&mut self, uri: &str, range: Range) -> io::Result<Value> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(uri) else {
            return Ok(json!([]));
        };
        let source = analyzed.compilation.files[analyzed.file].text();
        let range = text::text_range(source, range, self.encoding);
        Ok(answers::code_actions(
            &analyzed,
            self.library,
            range,
            uri,
            self.encoding,
        ))
    }

    /// The answer to `textDocument/semanticTokens/full`: what each word of the file is.
    fn semantic_tokens(&mut self, uri: &str) -> io::Result<Value> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(uri) else {
            return Ok(Value::Null);
        };
        Ok(requests::tokens::answer(&analyzed, self.encoding))
    }

    /// The answer to `workspace/symbol`: the public names of the project that contain `query`.
    fn workspace_symbols(&mut self, query: &str) -> io::Result<Value> {
        self.refresh()?;
        Ok(requests::symbols::answer(
            &self.workspace,
            self.library,
            query,
            self.encoding,
        ))
    }

    /// The answer to `textDocument/foldingRange`: the lines that can be folded.
    fn folding(&mut self, uri: &str) -> Value {
        self.workspace.text(uri).map_or(Value::Null, |source| {
            requests::folding::answer(source, self.encoding)
        })
    }

    /// The answer to `textDocument/inlayHint`: types and effects that were not written.
    fn inlays(&mut self, uri: &str, range: Option<Range>) -> io::Result<Value> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(uri) else {
            return Ok(Value::Null);
        };
        Ok(requests::inlay::answer(&analyzed, range, self.encoding))
    }

    /// The answer to `textDocument/references`: every use of the name at the place.
    fn references(&mut self, at: &At, declarations: Declarations) -> io::Result<Value> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(&at.uri) else {
            return Ok(Value::Null);
        };
        Ok(requests::names::references(
            &self.workspace,
            &analyzed,
            at.position,
            self.encoding,
            declarations,
        ))
    }

    /// The answer to `textDocument/prepareRename`: the range and text of a name that can change.
    fn prepare_rename(&mut self, id: &RequestId, at: &At) -> io::Result<()> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(&at.uri) else {
            return self.send(&reply::failure(
                Some(id),
                Failure::RequestFailed,
                "there is no name to rename here",
            ));
        };
        let source = analyzed.compilation.files[analyzed.file].text();
        let offset = text::offset(source, at.position, self.encoding);
        let Some(target) = analyzed.compilation.rename_target(analyzed.file, offset) else {
            return self.send(&reply::failure(
                Some(id),
                Failure::RequestFailed,
                "there is no name to rename here",
            ));
        };
        if let Some(message) =
            requests::rename::refused(analyzed.compilation, &target, self.library, self.host)
        {
            return self.send(&reply::failure(Some(id), Failure::RequestFailed, &message));
        }
        let source = analyzed.compilation.files[target.file].text();
        let range = reply::range(text::range(source, target.range, self.encoding));
        let result = json!({ "range": range, "placeholder": target.name });
        self.send(&reply::response(id, &result))
    }

    /// The answer to `textDocument/rename`: every edit that changes a name.
    fn rename(&mut self, id: &RequestId, at: &At, new_name: &str) -> io::Result<()> {
        self.refresh()?;
        let Some(analyzed) = self.workspace.analyzed(&at.uri) else {
            return self.send(&reply::failure(
                Some(id),
                Failure::RequestFailed,
                "there is no name to rename here",
            ));
        };
        let source = analyzed.compilation.files[analyzed.file].text();
        let offset = text::offset(source, at.position, self.encoding);
        let Some(target) = analyzed.compilation.rename_target(analyzed.file, offset) else {
            return self.send(&reply::failure(
                Some(id),
                Failure::RequestFailed,
                "there is no name to rename here",
            ));
        };
        if let Some(message) =
            requests::rename::refused(analyzed.compilation, &target, self.library, self.host)
        {
            return self.send(&reply::failure(Some(id), Failure::RequestFailed, &message));
        }
        let target_path = analyzed.compilation.files[target.file].path().to_owned();
        let target_offset = target.range.start();
        let first = match analyzed.compilation.rename(analyzed.file, offset, new_name) {
            Ok(plan) => plan,
            Err(problem) => {
                let message = requests::rename::problem(&problem);
                return self.send(&reply::failure(Some(id), Failure::RequestFailed, &message));
            }
        };
        let mut raw = requests::rename::raw_edits(analyzed.compilation, &first, self.encoding);
        let siblings = self.host.workspace_files(Path::new(&target_path));
        for sibling in siblings {
            let Some(compilation) = self
                .workspace
                .analyze_path(&sibling, self.host, self.library)
            else {
                continue;
            };
            let Some(file) = compilation
                .files
                .iter()
                .find(|(_, source)| source.path() == target_path)
                .map(|(id, _)| id)
            else {
                continue;
            };
            if let Ok(plan) = compilation.rename(file, target_offset, new_name) {
                raw.extend(requests::rename::raw_edits(
                    &compilation,
                    &plan,
                    self.encoding,
                ));
            }
        }
        let result = requests::rename::answer(&self.workspace, raw);
        self.send(&reply::response(id, &result))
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
    Highlight,
}
