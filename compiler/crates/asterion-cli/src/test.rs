//! `asterion test`

use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use asterion_compile::Source;
use asterion_render::Sources;

use crate::{disk, text};

/// Runs all tests of the program at `path`. They print their results themselves.
pub(crate) fn run(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let root = root(path);
    let files = match disk::source_files(&root) {
        Ok(files) => files,
        Err(error) => {
            writeln!(err, "{}: {error}", root.display())?;
            return Ok(ExitCode::FAILURE);
        }
    };
    if files.is_empty() {
        writeln!(err, "{}: there are no `.ast` files here", root.display())?;
        return Ok(ExitCode::FAILURE);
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
        return Ok(ExitCode::FAILURE);
    }
    let compilation = asterion_compile::compile(sources);
    let places = Sources {
        files: &compilation.files,
        find_node: &|node| compilation.find(node),
    };
    text::show_all(compilation.diagnostics.iter(), &places, err)?;
    match &compilation.program {
        Some(program) => run_with_node(&asterion_js::tests(program), err),
        None => Ok(ExitCode::FAILURE),
    }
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

fn run_with_node(code: &str, err: &mut impl Write) -> io::Result<ExitCode> {
    let mut command = Command::new("node");
    command.arg("--input-type=module").stdin(Stdio::piped());
    let mut node = match command.spawn() {
        Ok(node) => node,
        Err(error) if error.kind() == ErrorKind::NotFound => {
            writeln!(
                err,
                "tests run with Node, which is not installed: https://nodejs.org"
            )?;
            return Ok(ExitCode::FAILURE);
        }
        Err(error) => return Err(error),
    };
    if let Some(mut input) = node.stdin.take() {
        input.write_all(code.as_bytes())?;
    }
    Ok(if node.wait()?.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}
