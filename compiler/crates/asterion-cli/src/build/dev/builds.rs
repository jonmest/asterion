//! What `asterion dev` builds: a page, and for an app its service, which it also starts (PKG-22,
//! PKG-30). Each is built again when one of its own files changed.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use asterion_compile::Library;

use crate::build;
use crate::build::app::{self, App, Running, Start};
use crate::build::dev::events::Outcome;
use crate::build::dev::proxy::Api;
use crate::build::dev::watch::{Directly, Watched};
use crate::build::target::Target;

/// A package that is built again after its changes.
struct Part {
    folder: PathBuf,
    watched: Watched,
    /// Whether it changed. It is built once its files stay the same for one look, as an editor can
    /// write a file in several steps.
    has_changed: bool,
    /// How its last build went, or its start.
    outcome: Outcome,
}

/// The service of an app.
struct Service {
    app: App,
    target: Target,
    part: Part,
    /// The service of the last good build, unless it ended.
    running: Option<Running>,
}

/// The builds of one `asterion dev`.
pub(crate) struct Builds {
    page: Part,
    service: Option<Service>,
    /// The standard library, which every build uses again.
    library: Library,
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
            watched: Watched::new(folder, directly),
            has_changed: false,
            outcome: Outcome::Good,
        }
    }

    /// Whether the part has to be built now.
    fn is_due(&mut self) -> bool {
        if self.watched.changed() {
            self.has_changed = true;
            return false;
        }
        let is_due = self.has_changed;
        self.has_changed = false;
        is_due
    }
}

impl Service {
    /// Builds the service, and starts it in place of the one that runs, if the build is good.
    fn build(&mut self, library: &Library, err: &mut impl Write) -> io::Result<()> {
        let mut made = None;
        let (app, target) = (&self.app, self.target);
        self.part.outcome = shown(err, |err| {
            made = app::service(app, target, library, err)?;
            Ok(made.is_some())
        })?;
        let Some(program) = made else {
            return Ok(());
        };
        if let Some(running) = self.running.take() {
            running.stop()?;
        }
        match Running::start(&self.app, &program)? {
            Start::Listens(running) => {
                writeln!(err, "the service listens at {}", running.address)?;
                self.running = Some(running);
            }
            Start::Failed(why) => self.fail(why, err)?,
        }
        Ok(())
    }

    /// Notes that the service does not run, for the reason `why`.
    fn fail(&mut self, why: String, err: &mut impl Write) -> io::Result<()> {
        writeln!(err, "{why}")?;
        self.running = None;
        self.part.outcome = Outcome::Failed(why);
        Ok(())
    }

    /// Whether the service ended since the last look.
    fn has_ended(&mut self, err: &mut impl Write) -> io::Result<bool> {
        let ended = self.running.as_mut().map(Running::ended).transpose()?;
        let Some(why) = ended.flatten() else {
            return Ok(false);
        };
        self.fail(why, err)?;
        Ok(true)
    }
}

impl Builds {
    /// Builds the package in `path`, or the page and the service of `app`, and starts the service.
    pub(crate) fn new(path: &Path, app: Option<App>, err: &mut impl Write) -> io::Result<Self> {
        let library = Library::new();
        let folder = app.as_ref().map_or(path, |app| &app.page);
        let mut page = Part::new(folder, Directly::Watched);
        page.outcome = built(folder, &library, err)?;
        let service = app.map(|app| Service {
            target: app::usual_target(),
            part: Part::new(&app.service, Directly::Left),
            running: None,
            app,
        });
        let mut builds = Self {
            page,
            service,
            library,
        };
        if let Some(service) = &mut builds.service {
            if service.target == Target::JavaScript {
                writeln!(
                    err,
                    "the runtime library of the native target is not here, so the service runs as \
                     JavaScript"
                )?;
            }
            service.build(&builds.library, err)?;
        }
        Ok(builds)
    }

    /// Builds what changed since the last look. Whether something is different for the open pages.
    pub(crate) fn look(&mut self, err: &mut impl Write) -> io::Result<bool> {
        let is_page_due = self.page.is_due();
        let is_service_due = (self.service.as_mut()).is_some_and(|service| service.part.is_due());
        if is_page_due || is_service_due {
            writeln!(err, "\nchanged: building again")?;
        }
        if is_page_due {
            self.page.outcome = built(&self.page.folder, &self.library, err)?;
            self.page.watched.find_packages();
        }
        let mut has_ended = false;
        if let Some(service) = &mut self.service {
            if is_service_due {
                service.build(&self.library, err)?;
                service.part.watched.find_packages();
            } else {
                has_ended = service.has_ended(err)?;
            }
        }
        Ok(is_page_due || is_service_due || has_ended)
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
            Some(service) => match &service.running {
                Some(running) => Answering::Service(Api::service(running.address)),
                None => Answering::Nobody,
            },
        }
    }
}

/// Builds the package at `path`, and prints what `asterion build` prints.
fn built(path: &Path, library: &Library, err: &mut impl Write) -> io::Result<Outcome> {
    shown(err, |err| {
        Ok(build::run(path, library, err)? == ExitCode::SUCCESS)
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
