//! `asterion dev`: builds a page, serves its folder, and builds it again after each change
//! (PKG-22). One thread does all of it in turns, a hundred times a second: it takes new
//! connections, reads what came on them, answers each request that is whole, and now and then
//! looks for changes. Ctrl-C ends the process, which leaves nothing behind, as it starts no other
//! program and writes no file of its own.

use std::fmt::{self, Display, Formatter};
use std::io::{self, ErrorKind, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use asterion_compile::Library;

use crate::build;
use crate::build::dev::events::{Outcome, Pages};
use crate::build::dev::proxy::{Api, BadApi};
use crate::build::dev::watch::Watched;
use crate::build::dev::{connections, files};
use crate::disk;
use crate::packages::workspace;

/// How long one turn waits.
const TURN: Duration = Duration::from_millis(10);

/// Every how many turns the files are compared: five times a second.
const LOOK: u64 = 20;

/// Every how many turns closed pages are looked for.
const CHECK_PAGES: u64 = 1500;

/// The port that is tried first, and how many after it.
const FIRST_PORT: u16 = 8080;
const PORTS: u16 = 100;

/// The settings of `asterion dev`.
pub(crate) struct Options<'command> {
    /// The port that was chosen, if one was.
    pub(crate) port: Option<u16>,
    /// The URL of `--api`.
    pub(crate) api: Option<&'command str>,
}

/// Why `asterion dev` cannot start.
enum DevError {
    NotFolder(PathBuf),
    Workspace(PathBuf),
    Taken(u16),
    Api(BadApi),
}

impl Display for DevError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFolder(path) => write!(
                f,
                "{}: `asterion dev` needs the folder of a package",
                path.display()
            ),
            Self::Workspace(path) => write!(
                f,
                "{}: this is a workspace, and `asterion dev` needs one of its packages",
                path.display()
            ),
            Self::Taken(port) => write!(f, "the port {port} is taken: choose another one"),
            Self::Api(error) => write!(f, "{error}"),
        }
    }
}

/// What is served, and to whom.
pub(crate) struct Server {
    /// The folder of the package, as a full path.
    pub(crate) root: PathBuf,
    pub(crate) api: Option<Api>,
    pub(crate) pages: Pages,
    /// How the last build went.
    pub(crate) outcome: Outcome,
    /// The standard library, which every build uses again.
    pub(crate) library: Library,
}

/// Serves the package at `path` until the process is ended.
pub(crate) fn run(
    path: &Path,
    options: &Options<'_>,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let api = match options.api.map(Api::new).transpose() {
        Ok(api) => api,
        Err(error) => return refuse(&DevError::Api(error), err),
    };
    if !disk::is_folder(path) {
        return refuse(&DevError::NotFolder(path.to_owned()), err);
    }
    match workspace::programs(path) {
        Ok(programs) if programs.iter().any(|program| program != path) => {
            return refuse(&DevError::Workspace(path.to_owned()), err);
        }
        Ok(_) => {}
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(ExitCode::FAILURE);
        }
    }
    let listener = match listen(options.port)? {
        Ok(listener) => listener,
        Err(error) => return refuse(&error, err),
    };
    let library = Library::new();
    let mut server = Server {
        root: disk::full_path(path)?,
        api,
        pages: Pages::default(),
        outcome: built(path, &library, err)?,
        library,
    };
    let watched = Watched::new(path);
    writeln!(out, "serving http://{}/", listener.local_addr()?)?;
    out.flush()?;
    serve(&listener, &mut server, watched, path, err)
}

fn refuse(error: &DevError, err: &mut impl Write) -> io::Result<ExitCode> {
    writeln!(err, "{error}")?;
    Ok(ExitCode::FAILURE)
}

/// Listens on `port` of `127.0.0.1`, or on the first free port from 8080 on.
fn listen(port: Option<u16>) -> io::Result<Result<TcpListener, DevError>> {
    if let Some(port) = port {
        return match TcpListener::bind(("127.0.0.1", port)) {
            Ok(listener) => Ok(Ok(listener)),
            Err(error) if error.kind() == ErrorKind::AddrInUse => Ok(Err(DevError::Taken(port))),
            Err(error) => Err(error),
        };
    }
    for port in FIRST_PORT..FIRST_PORT.saturating_add(PORTS) {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", port)) {
            return Ok(Ok(listener));
        }
    }
    // The system knows a free one.
    TcpListener::bind(("127.0.0.1", 0)).map(Ok)
}

/// Answers requests, and builds again after changes. Ends only with an error.
fn serve(
    listener: &TcpListener,
    server: &mut Server,
    mut watched: Watched,
    path: &Path,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    listener.set_nonblocking(true)?;
    let mut waiting = Vec::new();
    // A change is built once the files stay the same for one look, as an editor can write a file
    // in several steps.
    let mut has_changed = false;
    for turn in 0_u64.. {
        connections::accept(listener, &mut waiting);
        connections::answer(&mut waiting, server);
        if turn % LOOK == 0 {
            if watched.changed() {
                has_changed = true;
            } else if has_changed {
                has_changed = false;
                writeln!(err, "\nchanged: building again")?;
                server.outcome = built(path, &server.library, err)?;
                server.pages.tell(&server.outcome);
                watched.find_packages();
            }
        }
        if turn % CHECK_PAGES == 0 {
            server.pages.check();
        }
        thread::sleep(TURN);
    }
    Ok(ExitCode::SUCCESS)
}

/// Builds the package at `path`, and prints what `asterion build` prints.
fn built(path: &Path, library: &Library, err: &mut impl Write) -> io::Result<Outcome> {
    let mut shown = Vec::new();
    let result = build::run(path, library, &mut shown);
    err.write_all(&shown)?;
    err.flush()?;
    let messages = without_colors(&String::from_utf8_lossy(&shown));
    match result {
        Ok(code) if code == ExitCode::SUCCESS => Ok(Outcome::Good),
        Ok(_) if messages.trim().is_empty() => Ok(Outcome::Failed("the build failed".to_owned())),
        Ok(_) => Ok(Outcome::Failed(messages)),
        Err(error) => {
            writeln!(err, "{error}")?;
            Ok(Outcome::Failed(format!("the build failed: {error}")))
        }
    }
}

/// `text` without the codes that color it in a terminal, which start with ESC and `[`, and end
/// with a letter.
fn without_colors(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut parts = text.split('\u{1b}');
    plain.push_str(parts.next().unwrap_or_default());
    for part in parts {
        let rest = part.strip_prefix('[').unwrap_or(part);
        let end = rest.find(|character: char| character.is_ascii_alphabetic());
        plain.push_str(end.and_then(|end| rest.get(end + 1..)).unwrap_or(rest));
    }
    plain
}

/// Sends `response`, and closes the connection.
pub(crate) fn send(mut stream: TcpStream, response: &[u8]) {
    // A browser that went away needs no answer.
    drop(stream.write_all(response));
    drop(stream.shutdown(Shutdown::Write));
}

/// Whether `asterion dev` forwards what no file answers.
pub(crate) fn api_of(server: &Server) -> files::Api {
    match server.api {
        Some(_) => files::Api::Given,
        None => files::Api::None,
    }
}

#[cfg(test)]
mod tests {
    use super::without_colors;

    // [PKG-22]
    #[test]
    fn the_page_gets_the_messages_without_colors() {
        let text = "\u{1b}[1m\u{1b}[31merror\u{1b}[0m: no\n";
        assert_eq!(without_colors(text), "error: no\n");
        assert_eq!(without_colors("plain"), "plain");
    }
}
