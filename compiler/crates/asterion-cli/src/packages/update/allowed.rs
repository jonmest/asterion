//! Whether the lines of a program still allow what its packages do after an update (PKG-11, PKG-17).

use std::io::{self, Write};
use std::path::PathBuf;

use crate::audit;
use crate::packages::lock::Mode;
use crate::packages::search::Found;
use crate::packages::update::manifests::Edit;
use crate::program::{self, Allows, Code, Files, Request, Session, Target};

/// A program with the packages that an update chose for it.
pub(super) struct Updated {
    /// Its path.
    pub(super) path: PathBuf,
    pub(super) found: Vec<Found>,
}

/// Whether each program allows what its packages do in it now, by the `asterion.toml` that it will
/// have, which has the same place in `manifests`. Says what a line does not allow.
pub(super) fn are_enough(
    programs: Vec<Updated>,
    manifests: &[Edit],
    library: &Session,
    err: &mut impl Write,
) -> io::Result<bool> {
    let mut are_enough = true;
    for (program, manifest) in programs.into_iter().zip(manifests) {
        let request = Request {
            mode: Mode::Leave,
            files: Files::Everything,
            allows: Allows::Skipped,
            target: None,
            code: Code::Unused,
            library,
        };
        let target = Target::Program(&program.path);
        let compiled = program::compile_found(&target, &request, program.found, err)?;
        let compiled = compiled.filter(|compiled| compiled.compilation.program.is_some());
        let Some(compiled) = compiled else {
            writeln!(
                err,
                "{}: this has errors with the new versions, so it was not checked whether a \
                 package uses more effects than `allows` lists: correct the errors, and run \
                 `asterion check`",
                program.path.display()
            )?;
            continue;
        };
        for problem in audit::problems(&compiled, &manifest.text) {
            writeln!(err, "{}\n", problem.shown(&manifest.file, &manifest.text))?;
            are_enough = false;
        }
    }
    Ok(are_enough)
}
