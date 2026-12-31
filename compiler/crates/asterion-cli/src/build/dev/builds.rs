//! What `asterion dev` builds: a page, and for an app its service, which it also starts (PKG-22,
//! PKG-30). Each is built again when one of its own files changed.

use std::io::{self, Write};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use crate::build::app::running::{self, Start};
use crate::build::app::{self, App};
use crate::build::dev::events::Outcome;
use crate::build::dev::program;
use crate::build::dev::proxy::Api;
use crate::build::record::File;
use crate::build::{self, Aim, native};
use crate::packages::search::targets;
use crate::program::Session;
use crate::text;
use crate::tools::watch::{self, Current, Directly, Moment, Watched};

/// A package that is built again after its changes.
struct Part {
    folder: PathBuf,
    watched: Watched,
    /// How its last build went, or its start.
    outcome: Outcome,
}

/// The service of an app.
struct Service {
    app: App,
    part: Part,
    /// The service of the last good build, unless it ended.
    current: Current,
    /// Where it listens, while it runs.
    address: Option<SocketAddr>,
}

/// The builds of one `asterion dev`.
pub(crate) struct Builds {
    page: Part,
    service: Option<Service>,
    /// The standard library, which every build uses again.
    library: Session,
}

/// Who answers the requests for the service of an app.
pub(crate) enum Answering {
    /// The service runs.
    Service(Api),
    /// It does not run.
    Nobody,
    /// The package is no app.
    NoService,
}

impl Part {
    fn new(folder: &Path, directly: Directly) -> Self {
        Self {
            folder: folder.to_owned(),
            watched: Watched::new(vec![folder.to_owned()], directly),
            outcome: Outcome::Good,
        }
    }
}

impl Service {
    /// Builds the service, and starts it in place of the one that runs, if the build is good and
    /// gives another program. What is saved while it is built is built too, before it starts.
    fn build(&mut self, library: &Session, err: &mut impl Write) -> io::Result<()> {
        let made = loop {
            let (mut made, mut said) = (None, Vec::new());
            library.start_again();
            self.part.watched.find_packages();
            self.part.outcome = shown(&mut said, |err| {
                made = executable(&self.app, library, err)?;
                Ok(made.is_some())
            })?;
            let Some(changed) = self.part.watched.already() else {
                err.write_all(&said)?;
                break made;
            };
            writeln!(err, "\nchanged: {}", watch::named(&changed))?;
        };
        let Some(made) = made else {
            return Ok(());
        };
        if self.current.is_same(&made.content) {
            return writeln!(
                err,
                "the change does not affect the service, which keeps running"
            );
        }
        self.address = None;
        program::stop(&self.current, err)?;
        match running::start(&self.app, made, &mut self.current)? {
            Start::Listens(address) => {
                writeln!(err, "the service listens at {address}")?;
                self.address = Some(address);
            }
            Start::Failed(why) => self.fail(why, err)?,
        }
        Ok(())
    }

    /// Notes that the service does not run, for the reason `why`.
    fn fail(&mut self, why: String, err: &mut impl Write) -> io::Result<()> {
        writeln!(err, "{why}")?;
        self.address = None;
        self.part.outcome = Outcome::Failed(why);
        Ok(())
    }

    /// Whether the service ended since the last look.
    fn has_ended(&mut self, err: &mut impl Write) -> io::Result<bool> {
        let Some(why) = running::ended(&self.current)? else {
            return Ok(false);
        };
        self.fail(why, err)?;
        Ok(true)
    }
}

/// The executable of the service of `app` for this machine. `None` after its problems were shown.
fn executable(app: &App, library: &Session, err: &mut impl Write) -> io::Result<Option<File>> {
    match app::service_target(app, None, err)? {
        Some(machine) => native::to_run(&app.service, machine, library, err),
        None => Ok(None),
    }
}

impl Builds {
    /// Builds the package in `path`, or the page and the service of `app`, and starts the service.
    pub(crate) fn new(path: &Path, app: Option<App>, err: &mut impl Write) -> io::Result<Self> {
        let library = Session::at(path);
        let folder = app.as_ref().map_or(path, |app| &app.page);
        let mut page = Part::new(folder, Directly::Watched);
        page.outcome = built(folder, &library, err)?;
        let service = match app {
            Some(app) => Some(Service {
                part: Part::new(&app.service, Directly::Left),
                current: Current::new()?,
                address: None,
                app,
            }),
            None => None,
        };
        let mut builds = Self {
            page,
            service,
            library,
        };
        if let Some(service) = &mut builds.service {
            service.build(&builds.library, err)?;
        }
        Ok(builds)
    }

    /// Builds what changed since the last look. Whether something is different for the open pages.
    pub(crate) fn look(&mut self, err: &mut impl Write) -> io::Result<bool> {
        let mut page = self.page.watched.settled();
        let service = self.service.as_mut();
        let mut service = service.and_then(|service| service.part.watched.settled());
        if page.is_none() && service.is_none() {
            let service = self.service.as_mut();
            return service.map_or(Ok(false), |service| service.has_ended(err));
        }
        // A file of both, or one that was saved with the others, is built at once with them.
        if page.is_none() {
            page = self.page.watched.already();
        }
        if let (None, Some(other)) = (&service, &mut self.service) {
            service = other.part.watched.already();
        }
        let changed = [page.as_deref(), service.as_deref()];
        let mut changed = changed.map(Option::unwrap_or_default).concat();
        changed.sort();
        changed.dedup();
        writeln!(err, "\nchanged: {}", watch::named(&changed))?;
        let begun = Moment::now();
        if page.is_some() {
            self.page.watched.find_packages();
            self.page.outcome = built(&self.page.folder, &self.library, err)?;
        }
        if let (Some(_), Some(other)) = (service, &mut self.service) {
            other.build(&self.library, err)?;
        }
        match self.outcome() {
            Outcome::Good => writeln!(err, "built in {}", text::seconds(begun.passed()))?,
            Outcome::Failed(_) => writeln!(err, "{}", program::WAITS)?,
        }
        Ok(true)
    }

    /// How long to wait before the next look.
    pub(crate) fn pause(&self) -> Duration {
        let of_service = self.service.as_ref();
        let of_service = of_service.map(|service| service.part.watched.pause());
        let of_page = self.page.watched.pause();
        of_service.map_or(of_page, |of_service| of_page.min(of_service))
    }

    /// How the last builds went: good, or the messages of those that failed.
    pub(crate) fn outcome(&self) -> Outcome {
        let service = self.service.as_ref().map(|service| &service.part.outcome);
        let all = [Some(&self.page.outcome), service];
        let failed: Vec<&str> = all
            .into_iter()
            .flatten()
            .filter_map(|outcome| match outcome {
                Outcome::Good => None,
                Outcome::Failed(messages) => Some(messages.trim_end()),
            })
            .collect();
        if failed.is_empty() {
            Outcome::Good
        } else {
            Outcome::Failed(failed.join("\n\n"))
        }
    }

    /// Who answers the requests for the service.
    pub(crate) fn answering(&self) -> Answering {
        match &self.service {
            None => Answering::NoService,
            Some(service) => match service.address {
                Some(address) => Answering::Service(Api::service(address)),
                None => Answering::Nobody,
            },
        }
    }
}

/// Builds the package at `path`, and prints what `asterion build` prints.
fn built(path: &Path, library: &Session, err: &mut impl Write) -> io::Result<Outcome> {
    library.start_again();
    shown(err, |err| {
        // What is wrong with a file that cannot be read is what the build says.
        let problem = targets::not_a_page(path).filter(|_| targets::are_known(path));
        if let Some(problem) = problem {
            writeln!(
                err,
                "{problem}\n  Or stop this `asterion dev` with Ctrl-C and start it again to run \
                 the program"
            )?;
            return Ok(false);
        }
        Ok(build::run(path, library, Aim::Working, err)? == ExitCode::SUCCESS)
    })
}

/// Prints what `build` writes, and gives it as the messages if `build` says that it failed.
fn shown(
    err: &mut impl Write,
    build: impl FnOnce(&mut Vec<u8>) -> io::Result<bool>,
) -> io::Result<Outcome> {
    let mut written = Vec::new();
    let result = build(&mut written);
    err.write_all(&written)?;
    err.flush()?;
    let messages = without_colors(&String::from_utf8_lossy(&written));
    match result {
        Ok(true) => Ok(Outcome::Good),
        Ok(false) if messages.trim().is_empty() => {
            Ok(Outcome::Failed("the build failed".to_owned()))
        }
        Ok(false) => Ok(Outcome::Failed(messages)),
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
