//! Renaming a declaration, or a module with its file. The result is compiled before the editor
//! gets it: if code would mean something else or have a new error, the answer says where.

use std::path::{Path, PathBuf};

use asterion_compile::{NameKind, RenameProblem};
use asterion_span::TextSize;
use serde_json::{Value, json};

use crate::host::{Host, Role};
use crate::renaming::edits::{Edits, Moved};
use crate::renaming::uses::{self, Target};
use crate::renaming::{checked, moving};
use crate::reply;
use crate::text;
use crate::workspace::{Analyzed, Around, Workspace};

/// Why a name is not changed.
pub(crate) enum Refusal {
    Name(RenameProblem),
    /// It is declared in the standard library.
    Library,
    /// It is declared in a package from a Git repository.
    Git,
    /// It is a module, and the editor cannot rename its file.
    NoFiles,
    /// A name in the code would stand for something else.
    Meaning {
        name: String,
        place: String,
    },
    /// The code would have an error that it does not have now.
    Error {
        message: String,
        place: String,
    },
}

/// Whether the editor can rename files as a part of a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilesOfEditor {
    Renamed,
    Fixed,
}

impl Refusal {
    pub(crate) fn message(&self) -> String {
        match self {
            Self::Name(problem) => self::problem(problem),
            Self::Library => "names in the standard library cannot be renamed".to_owned(),
            Self::Git => "names in a package from Git cannot be renamed".to_owned(),
            Self::NoFiles => "this is the name of a file, which this editor cannot rename from \
                              here: rename the file itself"
                .to_owned(),
            Self::Meaning { name, place } => {
                format!("`{name}` would then mean something else in {place}: choose another name")
            }
            Self::Error { message, place } => {
                format!("this name would cause an error in {place}: {message}")
            }
        }
    }
}

/// The message about a name that can never be changed, or not to the new one.
fn problem(problem: &RenameProblem) -> String {
    match problem {
        RenameProblem::NoName => "there is no name to rename here".to_owned(),
        RenameProblem::Unsupported => "this name cannot be renamed".to_owned(),
        RenameProblem::Foreign(name) => {
            format!(
                "`{name}` is also the name of the function in the foreign code, so it has to be \
                 changed there and here by hand"
            )
        }
        RenameProblem::Package(name) => format!(
            "`{name}` is a package: change its name in its `asterion.toml` and in those of the \
             packages that use it"
        ),
        RenameProblem::InvalidName(_) => {
            "this is not a valid name: use letters, digits, and `_`".to_owned()
        }
        RenameProblem::Taken(name) => format!("`{name}` already exists here"),
    }
}

/// The declaration at a place, if it can be renamed.
fn renamable(
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &mut Around<'_, impl Host>,
) -> Result<Target, Refusal> {
    let target = uses::target(analyzed, offset, around);
    let target = target.ok_or(Refusal::Name(RenameProblem::NoName))?;
    let is_library = analyzed.compilation.is_library(target.declared.place.file);
    if is_library || analyzed.role() != Role::Program {
        return Err(Refusal::Library);
    }
    if around.host.is_git_file(Path::new(&target.path)) {
        return Err(Refusal::Git);
    }
    let can = analyzed.compilation.is_renamable(&target.declared);
    can.map_err(Refusal::Name)?;
    Ok(target)
}

/// The answer to `textDocument/prepareRename`: the range and text of a name that can change.
pub(crate) fn prepare(
    analyzed: &Analyzed<'_>,
    offset: TextSize,
    around: &mut Around<'_, impl Host>,
) -> Result<Value, Refusal> {
    let target = renamable(analyzed, offset, around)?;
    let source = analyzed.compilation.files[analyzed.file].text();
    let range = text::range(source, target.declared.asked, around.encoding);
    Ok(json!({ "range": reply::range(range), "placeholder": target.declared.name }))
}

/// The answer to `textDocument/rename`: every change that gives the declaration another name.
pub(crate) fn rename(
    workspace: &Workspace,
    analyzed: &Analyzed<'_>,
    asked: &Asked<'_>,
    around: &mut Around<'_, impl Host>,
) -> Result<Value, Refusal> {
    let target = renamable(analyzed, asked.offset, around)?;
    let can = analyzed
        .compilation
        .can_rename(&target.declared, asked.new_name);
    can.map_err(Refusal::Name)?;
    let library = around.library;
    let mut edits = Edits::default();
    let programs;
    if target.declared.kind == NameKind::Module {
        if asked.files == FilesOfEditor::Fixed {
            return Err(Refusal::NoFiles);
        }
        let moved = vec![renamed_module(&target, asked.new_name, analyzed)];
        programs = moving::programs(workspace, &moved, around);
        edits = moving::edits(&programs, moved, library);
    } else {
        programs = target.programs(workspace, around);
        let old_name = &target.declared.name;
        for place in uses::of(&programs, &target, around) {
            let text = place.found.renamed(old_name, asked.new_name);
            edits.replace(&place.path, &place.source, place.replaced, text);
        }
    }
    for program in &programs {
        checked::check(workspace, program, &edits, around)?;
    }
    Ok(edits.answer(workspace, around.encoding))
}

/// The file of a module that gets another name, or the folder of a `lib.ast` (MOD-01).
fn renamed_module(target: &Target, new_name: &str, analyzed: &Analyzed<'_>) -> Moved {
    let file = PathBuf::from(&target.path);
    let module = analyzed
        .compilation
        .source_module(target.declared.place.file)
        .unwrap_or_default();
    let path = target.path.replace('\\', "/");
    if asterion_compile::is_module_of_folder(&path, module)
        && let Some(folder) = file.parent()
    {
        return Moved {
            from: folder.to_owned(),
            to: folder.with_file_name(new_name),
        };
    }
    let to = file.with_file_name(format!("{new_name}.ast"));
    Moved { from: file, to }
}

/// What a rename asks for.
pub(crate) struct Asked<'ask> {
    pub(crate) offset: TextSize,
    pub(crate) new_name: &'ask str,
    pub(crate) files: FilesOfEditor,
}
