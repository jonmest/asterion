//! Compiles the program in a folder, and runs it.

use std::fmt::Write as _;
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

/// The folder of `path` that contains the files of foreign code.
pub(crate) fn folder(path: &Path) -> PathBuf {
    let root = root(path);
    if root.is_dir() {
        return root;
    }
    let parent = root
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    parent.unwrap_or(Path::new(".")).to_owned()
}

/// The address of the folder with the files of foreign code, so that Node finds them.
pub(crate) fn address(path: &Path) -> io::Result<String> {
    let folder = disk::full_path(&folder(path))?;
    let mut address = "file://".to_owned();
    for byte in folder.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(byte) {
            address.push(char::from(*byte));
        } else {
            write!(address, "%{byte:02X}").ok();
        }
    }
    address.push('/');
    Ok(address)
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

/// Whether the files of foreign code are there. Reports the first one that is not. `functions` are
/// the names of the functions, each with its file.
pub(crate) fn has_foreign_files<'program>(
    path: &Path,
    functions: impl Iterator<Item = (&'program str, &'program str)>,
    err: &mut impl Write,
) -> io::Result<bool> {
    let folder = folder(path);
    for (name, file) in functions {
        let file = folder.join(file);
        if let Err(error) = disk::read(&file) {
            let file = file.display();
            writeln!(
                err,
                "{file}: {error}. The function `{name}` should be in it"
            )?;
            return Ok(false);
        }
    }
    Ok(true)
}

/// Runs JavaScript, which gets `arguments`. The exit code is that of Node.
pub(crate) fn run_with_node(
    code: &str,
    arguments: &[String],
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let mut command = Command::new("node");
    command.arg("--input-type=module");
    // Foreign code is always a module. Node would guess that, and warn about it, if a
    // folder above has a `package.json` that does not say so.
    command.arg("--disable-warning=MODULE_TYPELESS_PACKAGE_JSON");
    // `-` stands for the code, which comes through the standard input.
    command.arg("-").args(arguments);
    command.stdin(Stdio::piped());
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

/// Reports that a program cannot start, because it is a library (PRG-01).
pub(crate) fn no_main(path: &Path, err: &mut impl Write) -> io::Result<ExitCode> {
    let path = path.display();
    writeln!(
        err,
        "{path}: a program needs a function `main` in `main.ast`"
    )?;
    Ok(ExitCode::FAILURE)
}
