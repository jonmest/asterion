//! The files that connect both sides of the APIs of a package (PRG-25): those that are there, and those
//! that its effects ask for.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use asterion_compile::{Connection, MADE, Package};

use asterion_render::Sources;

use crate::program::{self, Files};
use crate::{disk, text};

/// How the files of a package differ from what its effects say.
#[derive(Debug, Default)]
pub(crate) struct Differences {
    /// How many effects have an `api`.
    pub(crate) count: usize,
    /// Those that are different or not there.
    different: Vec<Change>,
    /// Those whose effect is gone.
    left: Vec<PathBuf>,
    /// The lines that an index needs, so that other packages can use what is made.
    missing: Vec<Missing>,
}

/// A file that is not what its effect says.
#[derive(Debug)]
struct Change {
    file: PathBuf,
    /// What it should have.
    text: String,
}

/// A line that is not in an index.
#[derive(Debug)]
struct Missing {
    index: PathBuf,
    module: String,
}

/// Compares the files of the package at `path`. `None` if an effect cannot be an API, which is said.
pub(crate) fn differences(path: &Path, err: &mut impl Write) -> io::Result<Option<Differences>> {
    let Some(sources) = program::sources(path, Files::Program, err)? else {
        return Ok(None);
    };
    let root = program::root(path);
    let made = asterion_compile::connections(Package {
        sources: sources.clone(),
        ..Package::default()
    });
    if !made.diagnostics.is_empty() {
        let sources = Sources {
            files: &made.files,
            find_node: &|node| made.find(node),
        };
        text::show_all(made.diagnostics.iter(), &sources, err)?;
        return Ok(None);
    }
    let mut found = Differences {
        count: made.connections.len(),
        ..Differences::default()
    };
    let mut places = Vec::new();
    for Connection { module, text } in made.connections {
        let file = root.join(format!("{module}.ast"));
        let Ok(text) = asterion_fmt::format(&text) else {
            return Err(io::Error::other(format!("`{module}` cannot be laid out")));
        };
        let before = sources.iter().find(|source| source.module == module);
        if let Some(before) = before
            && !before.text.starts_with(MADE)
        {
            writeln!(
                err,
                "`asterion api write` needs the name `{}` for its own file, but this file was written by hand: rename it",
                file.display()
            )?;
            return Ok(None);
        }
        if before.is_none_or(|before| before.text != text) {
            found.different.push(Change {
                file: file.clone(),
                text,
            });
        }
        found.missing.extend(missing(&root, &module, &sources));
        places.push(file);
    }
    for source in &sources {
        let file = root.join(format!("{}.ast", source.module));
        if source.text.starts_with(MADE) && !places.contains(&file) {
            found.left.push(file);
        }
    }
    Ok(Some(found))
}

/// The line that the index beside a file does not have (MOD-34).
fn missing(root: &Path, module: &str, sources: &[asterion_compile::Source]) -> Option<Missing> {
    let folder = module.rsplit_once('/').map_or("", |(folder, _)| folder);
    let index = sources.iter().find(|source| {
        source.path.ends_with("lib.ast") && (source.module == folder || source.module == "lib")
    })?;
    let line = format!("import {module} ");
    let has_line = index.text.lines().any(|text| text.contains(&line));
    let is_there = has_line
        || index
            .text
            .lines()
            .any(|text| text.ends_with(line.trim_end()));
    (!is_there).then(|| Missing {
        index: root.join(folder).join("lib.ast"),
        module: module.to_owned(),
    })
}

impl Differences {
    /// Says what is different. Whether something is.
    pub(crate) fn say(&self, err: &mut impl Write) -> io::Result<bool> {
        for change in &self.different {
            let why = if disk::exists(&change.file)? {
                "is out of date"
            } else {
                "is missing"
            };
            writeln!(err, "`{}` {why}", change.file.display())?;
        }
        for file in &self.left {
            writeln!(
                err,
                "`{}` is no longer needed, because its effect or `api` was removed",
                file.display()
            )?;
        }
        Ok(!self.different.is_empty() || !self.left.is_empty())
    }

    /// Makes the files what their effects say. Whether one was changed.
    pub(crate) fn write(&self, out: &mut impl Write) -> io::Result<bool> {
        for change in &self.different {
            disk::replace(&change.file, &change.text)?;
            writeln!(out, "wrote `{}`", change.file.display())?;
        }
        for file in &self.left {
            disk::remove(file)?;
            writeln!(out, "removed `{}`", file.display())?;
        }
        for Missing { index, module } in &self.missing {
            writeln!(
                out,
                "add `pub import {module} (answer, at)` to `{}`, so that other packages can use it",
                index.display()
            )?;
        }
        Ok(!self.different.is_empty() || !self.left.is_empty())
    }
}
