//! `asterion dev`: builds a page, serves its folder, and builds it again after each change
//! (PKG-22), together with the service of an app (PKG-30). One thread does all of it in turns, a
//! hundred times a second: it takes new connections, reads what came on them, answers each request
//! that is whole, passes on what other servers sent, and now and then looks for changes. Ctrl-C
//! ends the process, which leaves nothing behind: it writes no file of its own, and the service of
//! an app ends with it (`app/keeper.rs`).

use std::fmt::{self, Display, Formatter};
use std::io::{self, ErrorKind, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use clap::{Arg, Command, value_parser};

use crate::build::app::{self, App, AppError};
use crate::build::dev::builds::{Answering, Builds};
use crate::build::dev::events::{Outcome, Pages};
use crate::build::dev::files::Folder;
use crate::build::dev::proxy::{Api, BadApi, Forwarded};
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

/// What `asterion dev` accepts.
pub(crate) fn command() -> Command {
    Command::new("dev")
        .about("Serves a page, and builds and loads it again after each change")
        .arg(
            Arg::new("path")
                .default_value(".")
                .value_parser(value_parser!(PathBuf))
                .help("The folder of the package, or of a workspace that is an app"),
        )
        .arg(
            Arg::new("port")
                .long("port")
                .value_parser(value_parser!(u16))
                .help("The port to listen on; otherwise 8080, or the next free one"),
        )
        .arg(
            Arg::new("api")
                .long("api")
                .help("A server, such as http://127.0.0.1:8082, for what no file answers"),
        )
}

/// Why `asterion dev` cannot start.
enum DevError {
    NotFolder(PathBuf),
    Workspace(PathBuf),
    Taken(u16),
    Api(BadApi),
    App(AppError),
    /// `--api` for an app, which has a service of its own.
    ApiOfApp(PathBuf),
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
            Self::App(error) => write!(f, "{error}"),
            Self::ApiOfApp(path) => write!(
                f,
                "{}: this app has a service of its own, so `--api` cannot name another one",
                path.display()
            ),
            Self::Taken(port) => write!(f, "the port {port} is taken: choose another one"),
            Self::Api(error) => write!(f, "{error}"),
        }
    }
}

/// Who answers what no file does.
pub(crate) enum Behind {
    /// Nobody: it is not found.
    Nobody,
    /// The server of `--api`, or the service of the app.
    Api(Api),
    /// The service of the app, which does not run.
    Down,
}

/// What is served, and to whom.
pub(crate) struct Server {
    /// The files that are served.
    pub(crate) folder: Folder,
    pub(crate) behind: Behind,
    /// The requests that were passed on, and whose answers are on their way.
    pub(crate) forwarded: Vec<Forwarded>,
    pub(crate) pages: Pages,
    /// How the last builds went.
    pub(crate) outcome: Outcome,
}

/// Serves the package or the app at `path` until the process is ended.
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
    let app = match app::at(path) {
        Ok(app) => app,
        Err(error) => return refuse(&DevError::App(error), err),
    };
    match &app {
        Some(_) if api.is_some() => return refuse(&DevError::ApiOfApp(path.to_owned()), err),
        Some(app) => {
            if let Err(error) = app.check() {
                return refuse(&DevError::App(error), err);
            }
        }
        None => match workspace::programs(path) {
            Ok(programs) if programs.iter().any(|program| program != path) => {
                return refuse(&DevError::Workspace(path.to_owned()), err);
            }
            Ok(_) => {}
            Err(error) => {
                writeln!(err, "{error}")?;
                return Ok(ExitCode::FAILURE);
            }
        },
    }
    let listener = match listen(options.port)? {
        Ok(listener) => listener,
        Err(error) => return refuse(&error, err),
    };
    let folder = served(path, app.as_ref())?;
    let builds = Builds::new(path, app, err)?;
    let mut server = Server {
        folder,
        behind: api.map_or(Behind::Nobody, Behind::Api),
        forwarded: Vec::new(),
        pages: Pages::default(),
        outcome: builds.outcome(),
    };
    writeln!(out, "serving http://{}/", listener.local_addr()?)?;
    out.flush()?;
    serve(&listener, &mut server, builds, err)
}

/// The files that are served: all in the folder of a package, or those of the page of an app.
fn served(path: &Path, app: Option<&App>) -> io::Result<Folder> {
    let Some(app) = app else {
        return Ok(Folder {
            root: disk::full_path(path)?,
            only: None,
        });
    };
    let mut only = vec!["index.html".to_owned(), "dist".to_owned()];
    only.extend(app.assets.iter().cloned());
    Ok(Folder {
        root: disk::full_path(&app.page)?,
        only: Some(only),
    })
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
    mut builds: Builds,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    listener.set_nonblocking(true)?;
    let mut waiting = Vec::new();
    server.follow(&builds);
    for turn in 0_u64.. {
        connections::accept(listener, &mut waiting);
        connections::answer(&mut waiting, server);
        connections::pass_on(server);
        if turn % LOOK == 0 && builds.look(err)? {
            server.follow(&builds);
            server.outcome = builds.outcome();
            server.pages.tell(&server.outcome);
        }
        if turn % CHECK_PAGES == 0 {
            server.pages.check();
        }
        thread::sleep(TURN);
    }
    Ok(ExitCode::SUCCESS)
}

impl Server {
    /// Passes requests on to the service of `builds` as it is now, if it has one.
    fn follow(&mut self, builds: &Builds) {
        match builds.answering() {
            Answering::Service(api) => self.behind = Behind::Api(api),
            Answering::Nobody => self.behind = Behind::Down,
            Answering::NoService => {}
        }
    }
}

/// Sends `response`, and closes the connection.
pub(crate) fn send(mut stream: TcpStream, response: &[u8]) {
    // A browser that went away needs no answer.
    drop(stream.write_all(response));
    drop(stream.shutdown(Shutdown::Write));
}

/// Whether `asterion dev` forwards what no file answers.
pub(crate) fn api_of(server: &Server) -> files::Api {
    match server.behind {
        Behind::Api(_) | Behind::Down => files::Api::Given,
        Behind::Nobody => files::Api::None,
    }
}
