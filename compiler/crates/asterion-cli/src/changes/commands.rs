//! The command lines of `asterion publish` and `asterion update`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};

use crate::changes::publish;
use crate::changes::release::{self, Goal};
use crate::packages::search::nearest::Place;
use crate::packages::update;
use crate::text;

/// Runs `asterion publish` (PKG-25), or only compares two folders (PKG-14).
pub(crate) fn publish(path: &Path, arguments: &ArgMatches) -> io::Result<ExitCode> {
    let (out, err) = (&mut text::output(), &mut text::errors());
    match arguments.get_one::<PathBuf>("against") {
        Some(earlier) => publish::check(path, earlier, out, err),
        None if arguments.get_flag("check") => release::run(path, Goal::Check, out, err),
        None => release::run(path, Goal::Tag, out, err),
    }
}

/// Runs `asterion update` (PKG-15).
pub(crate) fn update(arguments: &ArgMatches) -> io::Result<ExitCode> {
    let all = |id| {
        let texts = arguments.get_many::<String>(id).into_iter().flatten();
        texts.cloned().collect::<Vec<_>>()
    };
    let (out, err) = (&mut text::output(), &mut text::errors());
    match update::Wanted::read(all("packages"), all("accept")) {
        Ok(mut wanted) => {
            let place = match Place::around(&wanted.folder) {
                Ok(place) => place,
                Err(error) => {
                    let Some(folder) = wanted.named_folder() else {
                        return Err(io::Error::other(error));
                    };
                    writeln!(
                        err,
                        "`{folder}` is a folder here, and `asterion update` takes a name for that of \
                         a dependency: write `asterion update ./{folder}`"
                    )?;
                    return Ok(ExitCode::from(2));
                }
            };
            wanted.folder = place.path;
            update::run(&wanted, out, err)
        }
        Err(error) => {
            writeln!(err, "{error}")?;
            Ok(ExitCode::from(2))
        }
    }
}

/// Its path comes from the caller.
pub(crate) fn publish_command() -> Command {
    Command::new("publish")
        .about("Tests a package, compares it with its earlier versions, and makes the Git tag of its version")
        .arg(
            Arg::new("check")
                .long("check")
                .action(ArgAction::SetTrue)
                .help("Only reports, and makes no Git tag"),
        )
        .arg(
            Arg::new("against")
                .long("against")
                .value_parser(value_parser!(PathBuf))
                .requires("check")
                .help("Only compares the package with this folder, which has an earlier state of it"),
        )
}

pub(crate) fn update_command() -> Command {
    Command::new("update")
        .about("Moves packages from Git to their newest compatible versions, and compares them")
        .arg(Arg::new("packages").num_args(0..).help(
            "The packages, such as `json`, or `json@2` for a version that is not compatible; \
             otherwise all. An argument with `/` is the folder of the program",
        ))
        .arg(
            Arg::new("accept")
                .long("accept")
                .action(ArgAction::Append)
                .help("A package that may change more than its version says"),
        )
}
