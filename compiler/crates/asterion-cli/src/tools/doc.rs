//! `asterion doc`: the documentation of the package here, of what it uses, and of the standard
//! library, and the rules of the language (CMD-06).

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use asterion_doc::{Answer, Found, Module, ModuleText, terminal, website};
use asterion_spec::SpecRule;
use clap::{Arg, ArgAction, ArgMatches, Command};

use crate::disk::{self, Use};
use crate::packages::search::nearest;
use crate::packages::{search, workspace};
use crate::program::{self, Files};

/// How many things a search shows.
const MOST: usize = 25;

/// Where the website goes, inside of `dist`.
const FOLDER: &str = "doc";

/// What `asterion doc` accepts.
pub(crate) fn command() -> Command {
    Command::new("doc")
        .about(
            "Shows the documentation of the standard library, of this package, and of what it uses, \
             or a rule from a message",
        )
        .arg(Arg::new("name").num_args(0..).help(
            "A module, or a name in it, such as `std/net/http` or `list.map`, the ID of a rule, such as \
             `EFF-06`, or words to search for; otherwise lists the modules",
        ))
        .arg(
            Arg::new("html")
                .long("html")
                .action(ArgAction::SetTrue)
                .conflicts_with("name")
                .help("Writes all of it into `dist/doc`, as a website that needs no server"),
        )
}

/// A module of the packages here, or of the standard library.
struct Source {
    package: String,
    /// How other packages import it.
    path: String,
    text: String,
}

/// Runs `asterion doc` for the package that it is started in.
pub(crate) fn run(
    arguments: &ArgMatches,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let names = arguments.get_many::<String>("name").into_iter().flatten();
    let name = names.cloned().collect::<Vec<_>>().join(" ");
    if let Some(rule) = SpecRule::from_id(&name) {
        show_rule(rule, out)?;
        return Ok(ExitCode::SUCCESS);
    }
    let folder = nearest::here();
    let mut sources = sources_here(&folder, err)?;
    let title = sources.first().map(|source| source.package.clone());
    let mut library: Vec<_> = asterion_compile::library().collect();
    // `prelude` comes before `std/...`.
    library.sort_unstable();
    sources.extend(library.into_iter().map(|(path, text)| Source {
        package: "std".to_owned(),
        path: path.to_owned(),
        text: text.to_owned(),
    }));
    let sources = sources.iter().map(|source| ModuleText {
        package: &source.package,
        path: &source.path,
        text: &source.text,
    });
    let modules = asterion_doc::read(&sources.collect::<Vec<_>>());
    if arguments.get_flag("html") {
        let title = title.unwrap_or_else(|| "The standard library".to_owned());
        return write_website(&folder.join("dist"), &title, &modules, err);
    }
    if name.is_empty() {
        write!(out, "{}", terminal::modules(&modules))?;
        writeln!(
            err,
            "\n`asterion doc std/time` shows a module, and `asterion doc read a file` finds what \
             reads a file"
        )?;
        return Ok(ExitCode::SUCCESS);
    }
    show(&modules, &name, out, err)
}

/// Shows a rule of the language, after a wrong and a right program if there are any.
fn show_rule(rule: SpecRule, out: &mut impl Write) -> io::Result<()> {
    writeln!(out, "{rule}\n")?;
    if let Some(mistake) = rule.mistake() {
        writeln!(out, "{mistake}\n\nThe rule:")?;
    }
    // The terminal does not show Markdown, and bold markers only get in the way.
    writeln!(out, "{}", rule.text().replace("**", ""))
}

/// Shows what is called `name`, or what has its words.
fn show(
    modules: &[Module],
    name: &str,
    out: &mut impl Write,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let found = match asterion_doc::find(modules, name) {
        Answer::Named(found) => found,
        Answer::Known { found, note } => {
            let note = note.map(terminal::paragraph).unwrap_or_default();
            if found.is_empty() {
                write!(err, "{note}")?;
                return Ok(ExitCode::FAILURE);
            }
            let after = if note.is_empty() { "" } else { "\n" };
            write!(out, "{note}{after}{}", terminal::list(&found))?;
            return Ok(ExitCode::SUCCESS);
        }
        Answer::Similar { found, all_words } => {
            let what = if all_words {
                "The words"
            } else {
                "Some of the words"
            };
            writeln!(err, "nothing is called `{name}`. {what} are in:")?;
            found
        }
        Answer::Nothing => {
            writeln!(
                err,
                "nothing is called `{name}` or has these words in its comment. `asterion doc` lists the modules"
            )?;
            return Ok(ExitCode::FAILURE);
        }
    };
    if let [only] = &*found {
        write!(out, "{}", terminal::page(only))?;
        return Ok(ExitCode::SUCCESS);
    }
    let shown: Vec<Found<'_>> = found.iter().copied().take(MOST).collect();
    write!(out, "{}", terminal::list(&shown))?;
    if found.len() > MOST {
        writeln!(err, "and {} more", found.len() - MOST)?;
    }
    Ok(ExitCode::SUCCESS)
}

/// The modules of the package in `folder`, or of each package of the workspace there, and then
/// those of the packages that they use. There are none if `folder` is neither.
fn sources_here(folder: &Path, err: &mut impl Write) -> io::Result<Vec<Source>> {
    let programs = match workspace::programs(folder) {
        Ok(programs) => programs,
        Err(error) => {
            writeln!(err, "{error}")?;
            return Ok(Vec::new());
        }
    };
    let mut seen = Vec::new();
    let mut sources = Vec::new();
    for program in programs {
        let packages = match search::find(&program) {
            Ok(packages) => packages.found,
            Err(error) => {
                writeln!(err, "{error}")?;
                continue;
            }
        };
        for package in packages {
            // A folder without `asterion.toml` has no name.
            let Some(name) = package.name.filter(|name| !seen.contains(name)) else {
                continue;
            };
            let files = program::sources(&package.folder, Files::Program, err)?;
            sources.extend(files.unwrap_or_default().into_iter().map(|file| Source {
                path: match &*file.module {
                    "lib" => name.clone(),
                    module => format!("{name}/{module}"),
                },
                package: name.clone(),
                text: file.text,
            }));
            seen.push(name);
        }
    }
    Ok(sources)
}

/// Writes the website into `dist/doc`, in place of an earlier one.
fn write_website(
    dist: &Path,
    title: &str,
    modules: &[Module],
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    disk::create_folder(dist)?;
    // The folder can come from a stranger, so nothing goes through a link there.
    disk::remove_folder(&disk::inside(dist, FOLDER)?)?;
    for page in website::pages(title, modules) {
        let name = format!("{FOLDER}/{}", page.path);
        disk::write_inside(dist, &name, page.content.as_bytes(), Use::Reading)?;
    }
    let index = dist.join(FOLDER).join("index.html");
    writeln!(
        err,
        "wrote {}",
        index.strip_prefix(".").unwrap_or(&index).display()
    )?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::command;

    // [CMD-06]
    #[test]
    fn a_name_and_a_website_are_not_asked_for_together() {
        let ask = |arguments: &[&str]| command().try_get_matches_from(arguments).is_ok();
        assert!(ask(&["doc", "list.map"]) && ask(&["doc", "--html"]) && ask(&["doc"]));
        assert!(!ask(&["doc", "list.map", "--html"]));
    }
}
