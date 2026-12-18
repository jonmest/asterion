//! `asterion run`

use std::io::{self, ErrorKind, Write};
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, ExitCode};
use std::thread;
use std::time::Duration;

use crate::disk;
use crate::program::{self, Wanted};

/// Whether `asterion` may become Node, or has more to do after this program (PRG-05).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Replace {
    /// Nothing has to happen after Node ends.
    Yes,
    /// More packages follow, so `asterion` stays as their parent.
    No,
}

/// Runs the program at `path` with `arguments` (PRG-12), and ends with its exit code (PRG-05).
pub(crate) fn run(path: &Path, arguments: &[String], err: &mut impl Write) -> io::Result<ExitCode> {
    let compiled = program::compile(path, err)?;
    let Some((Some(program), places)) =
        compiled.map(|compiled| (compiled.compilation.program, compiled.places))
    else {
        return Ok(ExitCode::FAILURE);
    };
    let program = program.for_main();
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !program::has_foreign_files(functions, &places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    match asterion_js::start(&program, &program::addresses(&places)?) {
        Some(code) => run_with_node(&code, arguments, Replace::Yes, err),
        None => program::no_main(path, err),
    }
}

/// Runs JavaScript, which gets `arguments` and the standard input. The exit code is that of Node.
pub(crate) fn run_with_node(
    code: &str,
    arguments: &[String],
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    // The code is in a file, so that the standard input is free for the program (PRG-11).
    let file = disk::temporary("asterion", code.as_bytes())?;
    let mut command = Command::new("node");
    // Foreign code is always a module. Node would guess that, and warn about it, if a
    // folder above has a `package.json` that does not say so.
    command.arg("--disable-warning=MODULE_TYPELESS_PACKAGE_JSON");
    command.arg(&file).args(arguments);
    // Node removes the file once it has read it, so a signal or a kill leaves nothing behind.
    command.env("ASTERION_RUN_SCRIPT", &file);
    if replace == Replace::No {
        return run_without_exec(&mut command, &file, err);
    }
    // On Unix, asterion becomes Node, so a signal or a kill reaches Node and no child outlives
    // asterion (PRG-05). Nothing can happen after Node ends.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let error = command.exec();
        disk::remove(&file)?;
        node_error(error, err)
    }
    #[cfg(not(unix))]
    {
        run_without_exec(&mut command, &file, err)
    }
}

/// Runs Node as a child, and ends it when the parent is gone (PRG-05).
fn run_without_exec(
    command: &mut Command,
    file: &Path,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let (listener, port) = match listen_for_child() {
        Ok(parts) => parts,
        Err(error) => {
            remove_temporary(file)?;
            return Err(error);
        }
    };
    command.env("ASTERION_RUN_PARENT", port.to_string());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            remove_temporary(file)?;
            return node_error(error, err);
        }
    };
    let connection = match wait_for_connection(&listener, &mut child) {
        Ok(connection) => connection,
        Err(error) => {
            drop(child.kill());
            drop(child.wait());
            remove_temporary(file)?;
            return Err(error);
        }
    };
    let status = child.wait();
    drop(connection);
    remove_temporary(file)?;
    let status = status?;
    // There is no code if a signal ended Node.
    let code = status.code().map(u8::try_from);
    Ok(code
        .and_then(Result::ok)
        .map_or(ExitCode::FAILURE, ExitCode::from))
}

/// Listens on a loopback port that Node connects to. The connection is kept open until Node
/// ends, so when the parent is gone, Node sees it close (PRG-05).
fn listen_for_child() -> io::Result<(TcpListener, u16)> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    Ok((listener, port))
}

/// Waits for Node to connect, or for it to end without connecting.
fn wait_for_connection(listener: &TcpListener, child: &mut Child) -> io::Result<Option<TcpStream>> {
    listener.set_nonblocking(true)?;
    loop {
        match listener.accept() {
            Ok((connection, _)) => return Ok(Some(connection)),
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                if child.try_wait()?.is_some() {
                    return Ok(None);
                }
                thread::sleep(Duration::from_millis(1));
            }
            Err(error) => return Err(error),
        }
    }
}

/// Reports the error of starting Node, or a missing Node (PRG-05).
fn node_error(error: io::Error, err: &mut impl Write) -> io::Result<ExitCode> {
    if error.kind() != ErrorKind::NotFound {
        return Err(error);
    }
    writeln!(
        err,
        "programs run with Node, which is not installed: https://nodejs.org"
    )?;
    Ok(ExitCode::FAILURE)
}

/// Removes a temporary script, if Node has not done so already.
fn remove_temporary(file: &Path) -> io::Result<()> {
    match disk::remove(file) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}
