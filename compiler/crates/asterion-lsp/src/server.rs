//! The server: one thread that reads a message, handles it, and writes the answers.
//!
//! A change only marks its package. The package is analyzed when no other message has arrived
//! yet, or before a request about it is answered, so that several changes in a row are analyzed
//! once, for the latest text.

use std::io::{self, Read, Write};

use asterion_compile::{Library, RenameProblem};
use serde_json::{Value, json};

use crate::answers;
use crate::decode::{
    self, At, Client, Declarations, Incoming, Notification, Problem, RenamedFile, Request,
    RequestId, Watcher,
};
use crate::hints;
use crate::host::Host;
use crate::renaming::edits::Moved;
use crate::renaming::moving;
use crate::renaming::rename::{self, FilesOfEditor, Refusal};
use crate::reply::{self, Failure};
use crate::requests;
use crate::text::{self, Encoding, Range};
use crate::typing::{completion, signature};
use crate::uri;
use crate::wire::{self, Frame, Reader};
use crate::workspace::{Around, Publication, Workspace};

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
    client: Client,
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
        client: Client {
            encoding: Encoding::Utf16,
            files: FilesOfEditor::Fixed,
            watcher: Watcher::Missing,
        },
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
        // An editor asks for completion right after a letter. The answer comes first then, and the
        // analysis of the change after it.
        if reader.has_waiting() || server.host.has_input() {
            continue;
        }
        server.refresh()?;
        while !server.host.has_input() && server.check_dependent()? {}
        if server.workspace.is_behind() && !server.host.is_busy() {
            server.check_library()?;
        }
    }
}

/// What the workspace needs of the server. It borrows only these parts of it.
macro_rules! around {
    ($server:ident) => {
        &mut Around {
            host: &mut *$server.host,
            library: $server.library,
            encoding: $server.client.encoding,
        }
    };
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
            Notification::Initialized if self.client.watcher == Watcher::Offered => {
                let params = requests::capabilities::watch_files();
                self.send(&reply::request(
                    "watch",
                    "client/registerCapability",
                    &params,
                ))?;
            }
            Notification::Initialized | Notification::Exit => {}
            Notification::FilesChanged { uris } => self.workspace.files_changed(&uris),
            Notification::Opened { uri, text } => self.workspace.open(uri, text, self.host),
            Notification::Changed { uri, changes } => {
                self.workspace.change(&uri, changes, self.client.encoding);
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
        match self.answer(request)? {
            Ok(result) => self.send(&reply::response(id, &result)),
            Err(refusal) => {
                let message = refusal.message();
                self.send(&reply::failure(Some(id), Failure::RequestFailed, &message))
            }
        }
    }

    /// The answer to a request that comes at the right time.
    fn answer(&mut self, request: Request) -> io::Result<Result<Value, Refusal>> {
        Ok(Ok(match request {
            Request::Initialize { client } => {
                self.phase = Phase::Running;
                self.client = client;
                let folder = self.host.library_folder();
                self.workspace.library = folder.map(|folder| self.host.real_path(&folder));
                requests::capabilities::answer(client.encoding)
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
                self.refresh_for(&uri)?;
                let analyzed = self.workspace.analyzed(&uri);
                analyzed.map_or(Value::Null, |analyzed| {
                    answers::symbols(&analyzed, self.client.encoding)
                })
            }
            Request::Formatting { uri } => self.format(&uri)?,
            Request::CodeAction { uri, range } => self.code_actions(&uri, range)?,
            Request::References { at, declarations } => {
                self.about(&at, Question::References(declarations))?
            }
            Request::Highlight(at) => self.about(&at, Question::Highlight)?,
            Request::Implementation(at) => self.about(&at, Question::Implementation)?,
            Request::FilesRenamed { files } => self.files_renamed(&files)?,
            Request::Inlay { uri, range } => self.inlays(&uri, range)?,
            Request::Folding { uri } => self.folding(&uri),
            Request::WorkspaceSymbols { query } => self.workspace_symbols(&query)?,
            Request::SemanticTokens { uri } => self.semantic_tokens(&uri)?,
            Request::PrepareRename(at) => return self.rename(&at, None),
            Request::Rename { at, new_name } => return self.rename(&at, Some(&new_name)),
        }))
    }

    /// The answer to a question about a place, after the changes before it are analyzed.
    fn about(&mut self, at: &At, question: Question) -> io::Result<Value> {
        self.refresh_for(&at.uri)?;
        let Some(analyzed) = self.workspace.analyzed(&at.uri) else {
            return Ok(Value::Null);
        };
        let source = analyzed.compilation.files[analyzed.file].text();
        let offset = text::offset(source, at.position, self.client.encoding);
        let workspace = &self.workspace;
        let around = around!(self);
        Ok(match question {
            Question::Hover => answers::hover(&analyzed, offset, around),
            Question::Definition => answers::definition(workspace, &analyzed, offset, around),
            Question::Highlight => requests::names::highlight(&analyzed, offset, around),
            Question::Implementation => {
                requests::names::implementations(workspace, &analyzed, offset, around)
            }
            Question::References(declarations) => {
                let names = requests::names::references;
                names(workspace, &analyzed, offset, declarations, around)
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
        let question = completion::Question::new(&text, at.position, self.client.encoding);
        let mut found = question.candidates(&self.workspace.analyses(&at.uri), self.library, &text);
        if found.is_none() && self.workspace.has_changes() {
            self.refresh()?;
            let analyses = self.workspace.analyses(&at.uri);
            found = question.candidates(&analyses, self.library, &text);
        }
        if found.is_none() {
            let analyses = self.workspace.analyses(&at.uri);
            found = question.importable_members(&analyses, self.library, &text);
        }
        if found.is_none()
            && let Some(complete) = question.without_member(&text)
            && let Some(compiled) = self
                .workspace
                .analyze_instead(&at.uri, complete, around!(self))
        {
            let analyzed = self.workspace.find(&at.uri, &compiled);
            found = question.candidates(analyzed.as_slice(), self.library, &text);
        }
        let analyses = self.workspace.analyses(&at.uri);
        let importable = question.importable(&analyses, self.library);
        let candidates = found.unwrap_or_default();
        Ok(question.answer(&candidates, &importable, &text, self.client.encoding))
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
        let Some(call) = signature::Call::find(&text, at.position, self.client.encoding) else {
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
        self.refresh_for(uri)?;
        let Some(analyzed) = self.workspace.analyzed(uri) else {
            return Ok(json!([]));
        };
        let source = analyzed.compilation.files[analyzed.file].text();
        let range = text::text_range(source, range, self.client.encoding);
        let place = hints::Place {
            uri,
            address_of: &|path| self.workspace.address(path),
            range,
            encoding: self.client.encoding,
        };
        Ok(answers::code_actions(&analyzed, self.library, &place))
    }

    /// The answer to `textDocument/semanticTokens/full`: what each word of the file is.
    fn semantic_tokens(&mut self, uri: &str) -> io::Result<Value> {
        self.refresh_for(uri)?;
        let Some(analyzed) = self.workspace.analyzed(uri) else {
            return Ok(Value::Null);
        };
        Ok(requests::tokens::answer(&analyzed, self.client.encoding))
    }

    /// The answer to `workspace/symbol`: the names of the workspace that contain `query`.
    fn workspace_symbols(&mut self, query: &str) -> io::Result<Value> {
        self.refresh()?;
        Ok(requests::symbols::answer(
            &self.workspace,
            query,
            around!(self),
        ))
    }

    /// The answer to `textDocument/foldingRange`: the lines that can be folded.
    fn folding(&mut self, uri: &str) -> Value {
        self.workspace.text(uri).map_or(Value::Null, |source| {
            requests::folding::answer(source, self.client.encoding)
        })
    }

    /// The answer to `textDocument/inlayHint`: types and effects that were not written.
    fn inlays(&mut self, uri: &str, range: Option<Range>) -> io::Result<Value> {
        self.refresh_for(uri)?;
        let Some(analyzed) = self.workspace.analyzed(uri) else {
            return Ok(Value::Null);
        };
        Ok(requests::inlay::answer(
            &analyzed,
            range,
            self.client.encoding,
        ))
    }

    /// The answer to `textDocument/prepareRename`, or to `textDocument/rename` with a new name.
    fn rename(&mut self, at: &At, new_name: Option<&str>) -> io::Result<Result<Value, Refusal>> {
        self.refresh_for(&at.uri)?;
        let Some(analyzed) = self.workspace.analyzed(&at.uri) else {
            return Ok(Err(Refusal::Name(RenameProblem::NoName)));
        };
        let source = analyzed.compilation.files[analyzed.file].text();
        let offset = text::offset(source, at.position, self.client.encoding);
        let around = around!(self);
        Ok(match new_name {
            None => rename::prepare(&analyzed, offset, around),
            Some(new_name) => {
                let asked = rename::Asked {
                    offset,
                    new_name,
                    files: self.client.files,
                };
                rename::rename(&self.workspace, &analyzed, &asked, around)
            }
        })
    }

    /// The answer to `workspace/willRenameFiles`: the changes of the imports.
    fn files_renamed(&mut self, files: &[RenamedFile]) -> io::Result<Value> {
        self.refresh()?;
        let paths = files.iter().filter_map(|file| {
            let from = self.host.real_path(&uri::to_path(&file.old)?);
            Some(Moved {
                from,
                to: uri::to_path(&file.new)?,
            })
        });
        let paths: Vec<_> = paths.collect();
        let programs = moving::programs(&self.workspace, &paths, around!(self));
        let edits = moving::edits(&programs, paths, self.library);
        let answer = edits.text_answer(&self.workspace, self.client.encoding);
        Ok(answer.unwrap_or_default())
    }

    fn format(&mut self, uri: &str) -> io::Result<Value> {
        let Some(text) = self.workspace.text(uri) else {
            return Ok(Value::Null);
        };
        if let Some(edits) = answers::formatting(text, self.client.encoding) {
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
        let publications = self.workspace.refresh(around!(self));
        self.publish(publications)
    }

    /// The same, before a question about a document, whose package may wait for another one.
    fn refresh_for(&mut self, uri: &str) -> io::Result<()> {
        self.refresh()?;
        let publications = self.workspace.check_if_waiting(uri, around!(self));
        self.publish(publications)
    }

    /// Checks one of the packages that use a changed one. Says whether there was one.
    fn check_dependent(&mut self) -> io::Result<bool> {
        let publications = self.workspace.check_dependent(around!(self));
        let was_there = publications.is_some();
        self.publish(publications.unwrap_or_default())?;
        Ok(was_there)
    }

    /// Checks the files of a standard library that a changed declaration may have broken.
    fn check_library(&mut self) -> io::Result<()> {
        let publications = self.workspace.check_library(around!(self));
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
    Implementation,
    References(Declarations),
}
