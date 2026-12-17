//! Compiles the program in a folder, and runs it.

use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use asterion_compile::{Compilation, Source};
use asterion_render::Sources;

use crate::{disk, text};

/// Compiles the program at `path`, and shows its problems. `None` if its files cannot be read.
pub(crate) fn compile(path: &Path, err: &mut impl Write) -> io::Result<Option<Compilation>> {
    let root = root(path);
    let files = match disk::source_files(&root) {
        Ok(files) => files,
        Err(error) => {
            writeln!(err, "{}: {error}", root.display())?;
            return Ok(None);
        }
    };
    if files.is_empty() {
        writeln!(err, "{}: there are no `.ast` files here", root.display())?;
        return Ok(None);
    }
    let mut sources = Vec::new();
    for file in &files {
        if let Some(text) = text::read(file, err)? {
            sources.push(Source {
                path: file.to_string_lossy().into_owned(),
                module: module(file, &root),
                text,
            });
        }
    }
    if sources.len() < files.len() {
        return Ok(None);
    }
    let compilation = asterion_compile::compile(sources);
    let places = Sources {
        files: &compilation.files,
        find_node: &|node| compilation.find(node),
    };
    text::show_all(compilation.diagnostics.iter(), &places, err)?;
    Ok(Some(compilation))
}

/// The folder that the paths of modules start from (MOD-01), or a single file.
fn root(path: &Path) -> PathBuf {
    let src = path.join("src");
    if src.is_dir() { src } else { path.to_owned() }
}

/// The path of the module in `file`, such as `domain/order`.
fn module(file: &Path, root: &Path) -> String {
    let inside = file.strip_prefix(root).unwrap_or(file);
    let path = if inside.as_os_str().is_empty() {
        Path::new(file.file_name().unwrap_or_default())
    } else {
        inside
    };
    let path = path.with_extension("");
    let parts = path.iter().map(|part| part.to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}

/// Runs JavaScript. The exit code is that of Node.
pub(crate) fn run_with_node(code: &str, err: &mut impl Write) -> io::Result<ExitCode> {
    let mut command = Command::new("node");
    command.arg("--input-type=module").stdin(Stdio::piped());
    let mut node = match command.spawn() {
        Ok(node) => node,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            writeln!(
                err,
                "programs run with Node, which is not installed: https://nodejs.org"
            )?;
            return Ok(ExitCode::FAILURE);
        }
        Err(error) => return Err(error),
    };
    if let Some(mut input) = node.stdin.take() {
        input.write_all(code.as_bytes())?;
    }
    // There is no code if a signal ended Node.
    let code = node.wait()?.code().map(u8::try_from);
    Ok(code
        .and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from))
}
