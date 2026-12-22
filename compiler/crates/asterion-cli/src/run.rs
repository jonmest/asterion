//! `asterion run` for the browser: the JavaScript of a page or of its tests, with Node.

use std::fmt::Write as _;
use std::io::{self, ErrorKind, Write};
use std::iter;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, ExitCode};
use std::thread;
use std::time::Duration;

use asterion_compile::{Library, PackageTarget};

use crate::disk;
use crate::program::{self, Place, Wanted};
use crate::text;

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
    let library = Library::new();
    let compiled = program::compile(path, Some(PackageTarget::Browser), &library, err)?;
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
    match asterion_js::start(&program, &addresses(&places)?) {
        Some(code) => run_with_node(&code, arguments, None, Replace::Yes, err),
        None => text::no_main(path, err),
    }
}

/// How long a part of the program in the environment of Node may be. Linux allows 128 KiB for one
/// variable, so this stays below.
const CHUNK: usize = 100_000;

/// What Node runs when the program is in its environment, and not in a file. Node cannot read a
/// program from the standard input, which the program needs for itself (PRG-11), and one
/// argument may not be longer than 128 KiB. The environment has room for the parts instead.
const BOOTSTRAP: &str = r#"
const env = process.env;
let code = "";
for (let part = 0; env["ASTERION_RUN_CODE_" + part] !== undefined; part++) {
  code += env["ASTERION_RUN_CODE_" + part];
  delete env["ASTERION_RUN_CODE_" + part];
}
// The arguments of the program come at the same place as when Node runs a file.
process.argv.splice(1, 0, "asterion");
await import("data:text/javascript;base64," + Buffer.from(code).toString("base64"));
"#;

/// Whether Node started.
enum Started {
    /// Node ran the program and ended, or `asterion` is Node now and never comes back.
    Ended(ExitCode),
    /// Node did not start, for the reason that the operating system gave.
    Not(io::Error),
}

/// Runs JavaScript, which gets `arguments` and the standard input, and `variable` with the value
/// `1` in its environment. The exit code is that of Node.
///
/// The code goes to Node in its environment, so that no file can be left behind, whatever
/// happens to the program. If the operating system refuses that, because the code is too large
/// for it, the code is in a temporary file instead.
pub(crate) fn run_with_node(
    code: &str,
    arguments: &[String],
    variable: Option<&str>,
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let mut command = node();
    command.envs(variable.map(|name| (name, "1")));
    command
        .args(["--input-type=module", "-e", BOOTSTRAP, "--"])
        .args(arguments);
    for (number, part) in parts(code).enumerate() {
        command.env(format!("ASTERION_RUN_CODE_{number}"), part);
    }
    match start(&mut command, replace)? {
        Started::Ended(code) => Ok(code),
        Started::Not(error) if error.kind() == ErrorKind::NotFound => node_error(error, err),
        Started::Not(_) => run_with_file(code, arguments, variable, replace, err),
    }
}

/// The parts of `code`, which are cut between two characters.
fn parts(code: &str) -> impl Iterator<Item = &str> {
    let mut rest = code;
    iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let mut end = rest.len().min(CHUNK);
        while !rest.is_char_boundary(end) {
            end -= 1;
        }
        let (part, after) = rest.split_at(end);
        rest = after;
        Some(part)
    })
}

/// Node, without its arguments.
fn node() -> Command {
    let mut command = Command::new("node");
    // Foreign code is always a module. Node would guess that, and warn about it, if a
    // folder above has a `package.json` that does not say so.
    command.arg("--disable-warning=MODULE_TYPELESS_PACKAGE_JSON");
    command
}

/// Runs JavaScript from a temporary file. Node removes the file once the program starts, so a
/// signal or a kill leaves nothing behind then. A program that cannot be loaded does.
fn run_with_file(
    code: &str,
    arguments: &[String],
    variable: Option<&str>,
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let file = disk::temporary("asterion", code.as_bytes())?;
    let mut command = node();
    command.arg(&file).args(arguments);
    command.env("ASTERION_RUN_SCRIPT", &file);
    command.envs(variable.map(|name| (name, "1")));
    let started = start(&mut command, replace);
    // Nothing else removes the file if Node did not start, or did not load the program.
    remove_temporary(&file)?;
    match started? {
        Started::Ended(code) => Ok(code),
        Started::Not(error) => node_error(error, err),
    }
}

/// Starts Node. `asterion` becomes Node if it can (PRG-05).
fn start(command: &mut Command, replace: Replace) -> io::Result<Started> {
    if replace == Replace::No {
        return run_without_exec(command);
    }
    // On Unix, asterion becomes Node, so a signal or a kill reaches Node and no child outlives
    // asterion (PRG-05). Nothing can happen after Node ends.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Ok(Started::Not(command.exec()))
    }
    #[cfg(not(unix))]
    {
        run_without_exec(command)
    }
}

/// Runs Node as a child, and ends it when the parent is gone (PRG-05).
fn run_without_exec(command: &mut Command) -> io::Result<Started> {
    let (listener, port) = listen_for_child()?;
    command.env("ASTERION_RUN_PARENT", port.to_string());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ok(Started::Not(error)),
    };
    let connection = match wait_for_connection(&listener, &mut child) {
        Ok(connection) => connection,
        Err(error) => {
            drop(child.kill());
            drop(child.wait());
            return Err(error);
        }
    };
    let status = child.wait();
    drop(connection);
    // There is no code if a signal ended Node.
    let code = status?.code().map(u8::try_from);
    Ok(Started::Ended(
        code.and_then(Result::ok)
            .map_or(ExitCode::FAILURE, ExitCode::from),
    ))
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
        "the JavaScript of a page runs here with Node, which is not installed: \
         https://nodejs.org. Native programs do not need it"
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

/// The addresses of the folders with the files of foreign code, one for each package, so that Node
/// finds them.
pub(crate) fn addresses(places: &[Place]) -> io::Result<Vec<String>> {
    places.iter().map(|place| address(&place.foreign)).collect()
}

fn address(folder: &Path) -> io::Result<String> {
    let folder = disk::full_path(folder)?;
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
