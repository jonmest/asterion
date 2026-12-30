//! A program that comes from the standard input: a file, or a few lines (CMD-04).

use std::io::{self, Write};
use std::path::Path;

use asterion_compile::{Excerpt, Origin, PackageTarget, Source};

use crate::packages::lock::Mode;
use crate::packages::manifest;
use crate::packages::search::nearest;
use crate::program::sources::{self, Files};
use crate::program::{self, Allows, Code, Compiled, Request, Session, Target};
use crate::{disk, text};

/// What `asterion run` is given instead of a path.
pub(crate) const INPUT: &str = "-";

/// Compiles the program at `path` as `compile` does, to run it. With `-`, the program is what the
/// standard input has.
pub(crate) fn compile_to_run(
    path: &Path,
    target: PackageTarget,
    code: Code,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<Option<Compiled>> {
    let request = Request {
        mode: Mode::Keep,
        files: Files::Program,
        allows: Allows::Checked,
        target: Some(target),
        code,
        library,
    };
    if path != Path::new(INPUT) {
        return program::compile_files(&Target::Program(path), &request, err);
    }
    let Some(text) = text::read_input(err)? else {
        return Ok(None);
    };
    let input = Target::Input {
        text: &text,
        folder: &nearest::here(),
    };
    program::compile_files(&input, &request, err)
}

/// The code of the program itself.
pub(super) struct Own {
    pub(super) sources: Vec<Source>,
    pub(super) excerpts: Vec<Excerpt>,
}

/// The modules of the package in `folder`, with `text` in the place of its `main`. If `folder` is
/// no package, its other files have nothing to do with the program.
pub(super) fn own(folder: &Path, text: &str, err: &mut impl Write) -> io::Result<Option<Own>> {
    let mut sources = if disk::is_file(&folder.join(manifest::FILE)) {
        match sources::sources(folder, Files::Program, err)? {
            Some(sources) => sources,
            None => return Ok(None),
        }
    } else {
        Vec::new()
    };
    sources.retain(|source| source.module != "main");
    let source = Source {
        path: "standard input".to_owned(),
        module: "main".to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    let mut excerpts = Vec::new();
    match Excerpt::program(source.clone()) {
        Some(lines) => excerpts.push(lines),
        None => sources.push(source),
    }
    Ok(Some(Own { sources, excerpts }))
}
