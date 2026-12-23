//! What changes when the file of a module gets another path: the imports of it in all packages of
//! the workspace, and the name before the dot where it is used.

use std::path::{Path, PathBuf};

use asterion_compile::{Compilation, Imported, Library, Source};
use asterion_span::{FileId, TextRange};

use crate::host::{Host, Role};
use crate::renaming::edits::{Edits, Moved};
use crate::workspace::{Around, Program, Workspace};

/// The module that has the name of its package in imports.
const ROOT: &str = "lib";

/// The packages whose code can import the modules in these files.
pub(crate) fn programs<'workspace>(
    workspace: &'workspace Workspace,
    moved: &[Moved],
    around: &mut Around<'_, impl Host>,
) -> Vec<Program<'workspace>> {
    let mut packages: Vec<PathBuf> = Vec::new();
    for moved in moved {
        packages.push(moved.from.clone());
        packages.extend(around.host.workspace_files(&moved.from));
    }
    let mut programs = workspace.programs(&packages, "import", around);
    // The names of the modules of the standard library are part of the compiler.
    programs.retain(|program| program.loaded.role == Role::Program);
    programs
}

/// The changes of the text in `programs` for files that get another path. Files that are no
/// modules after it are left out.
pub(crate) fn edits(programs: &[Program<'_>], moved: Vec<Moved>, library: &Library) -> Edits {
    let mut edits = Edits::default();
    for compilation in programs.iter().map(Program::compilation) {
        for (file, _) in compilation.files.iter() {
            if !compilation.is_library(file) {
                add(compilation, library, file, &moved, &mut edits);
            }
        }
    }
    edits.moved = moved;
    edits
}

fn add(
    compilation: &Compilation,
    library: &Library,
    file: FileId,
    moved: &[Moved],
    edits: &mut Edits,
) {
    let source = &compilation.files[file];
    let to = |module: FileId| {
        let path = Path::new(compilation.files[module].path());
        let new_path = moved.iter().find_map(|moved| moved.path_of(path))?;
        let old = compilation.source_module(module)?;
        let new = module_at(path, old, &new_path)?;
        (old != ROOT && new != ROOT && old != new).then(|| (old.to_owned(), new))
    };
    let imports = compilation.imports_in(library, file);
    for import in &imports {
        let written = text_at(source.text(), import.range);
        if let Some((old, new)) = to(import.module)
            && let Some(before) = written.strip_suffix(old.as_str())
        {
            let path = format!("{before}{new}");
            edits.replace(source.path(), source.text(), import.range, path);
        }
    }
    for found in compilation.uses_in(library, file) {
        let is_module = found.place.range.is_empty();
        let in_import = |import: &Imported| import.range.contains_range(found.range);
        if !is_module || imports.iter().any(in_import) {
            continue;
        }
        if let Some((_, new)) = to(found.place.file) {
            let name = new.rsplit('/').next().unwrap_or_default().to_owned();
            edits.replace(source.path(), source.text(), found.range, name);
        }
    }
}

fn text_at(source: &str, range: TextRange) -> &str {
    source
        .get(usize::from(range.start())..usize::from(range.end()))
        .unwrap_or_default()
}

/// The path of the module of a source whose file gets the path `to`.
pub(crate) fn module_after(source: &Source, to: &str) -> Option<String> {
    module_at(Path::new(&source.path), &source.module, Path::new(to))
}

/// The module in the file `to`, for a file `from` with the module `module` in the same package.
/// `None` if it is no module of that package.
fn module_at(from: &Path, module: &str, to: &Path) -> Option<String> {
    let written = |path: &Path| Some(path.to_str()?.replace('\\', "/"));
    let from = written(from)?;
    // A single file is a program, whatever it is called.
    let folder = asterion_compile::root_of(&from, module)
        .or_else(|| from.rfind('/').and_then(|at| from.get(..=at)))?;
    let to = written(to)?;
    let below = to.strip_prefix(folder)?;
    let path = asterion_compile::module_of_path(below.strip_suffix(".ast").map(|_| below)?);
    let is_name = |part: &str| {
        part.starts_with(|first: char| first.is_ascii_lowercase())
            && part
                .chars()
                .all(|letter| letter.is_ascii_alphanumeric() || letter == '_')
            && !asterion_compile::is_keyword(part)
    };
    path.split('/').all(is_name).then_some(path)
}
