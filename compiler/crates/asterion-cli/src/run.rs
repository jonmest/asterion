//! `asterion run` for the browser: the JavaScript of a page or of its tests, with Node.

use std::fmt::Write as _;
use std::io::{self, ErrorKind, Write};
use std::iter;
use std::net::{TcpListener, TcpStream};
use std::path::Path;
use std::process::{Child, Command, ExitCode};
use std::thread;
use std::time::Duration;

use asterion_compile::PackageTarget;
use asterion_core::FoundBy;
use asterion_spec::library::names::BROWSER;

use crate::build::foreign::{self, Wanted};
use crate::disk;
use crate::program::{self, Code, Session};
use crate::test::Variable;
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
    let library = Session::new();
    let compiled =
        program::compile_to_run(path, PackageTarget::Browser, Code::Plain, &library, err)?;
    let Some(program::Compiled {
        compilation,
        places,
        ..
    }) = compiled
    else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(program) = compilation.program else {
        return Ok(ExitCode::FAILURE);
    };
    if compilation.effects.iter().any(|name| name == BROWSER.name) {
        let path = path.display();
        writeln!(
            err,
            "this program is a page, which only a browser can show: `asterion dev {path}` serves \
             it, and `asterion test {path}` runs its tests without a browser"
        )?;
        return Ok(ExitCode::FAILURE);
    }
    let program = program.with_keys_found_by(FoundBy::Order).for_main();
    let functions = program.foreign.iter().map(|function| Wanted {
        name: &function.name,
        file: &function.file,
        package: function.package,
    });
    if !foreign::has_foreign_files(functions, &places, err)? {
        return Ok(ExitCode::FAILURE);
    }
    match asterion_js::start(&program, &foreign::addresses(&places)?) {
        Some(code) => run_with_node(&code, arguments, &[], Replace::Yes, err),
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

/// The script that checks Node's version and ignores the warning about a module in a package
/// without `"type": "module"`. It runs before the program, so Node needs no option that an old
/// version does not know.
fn node_prelude() -> String {
    format!(
        r#"
const nodeVersion = process.versions.node;
const nodeParts = nodeVersion.split(".");
const nodeOlder = nodeParts.length >= 2
  && /^\d+$/.test(nodeParts[0]) && /^\d+$/.test(nodeParts[1])
  && (Number(nodeParts[0]) < {major}
    || (Number(nodeParts[0]) === {major} && Number(nodeParts[1]) < {minor}));
if (nodeOlder) {{
  process.stderr.write("the JavaScript of a page runs here with Node {major}.{minor} or later, and `node` is " + nodeVersion + ": https://nodejs.org. Native programs do not need it\n");
  process.exit(1);
}}
const emitWarning = process.emitWarning;
process.emitWarning = function (warning, ...rest) {{
  const options = rest[0];
  const code = typeof options === "object" && options !== null ? options.code : undefined;
  if (code === "MODULE_TYPELESS_PACKAGE_JSON" || String(warning).includes("MODULE_TYPELESS_PACKAGE_JSON")) return;
  return emitWarning.call(process, warning, ...rest);
}};
"#,
        major = OLDEST_NODE.0,
        minor = OLDEST_NODE.1
    )
}

/// Whether Node started.
enum Started {
    /// Node ran the program and ended, or `asterion` is Node now and never comes back.
    Ended(ExitCode),
    /// Node did not start, for the reason that the operating system gave.
    Not(io::Error),
}

/// Runs JavaScript, which gets `arguments` and the standard input, and `variables` in its
/// environment. The exit code is that of Node.
///
/// The code goes to Node in its environment, so that no file can be left behind, whatever
/// happens to the program. If the operating system refuses that, because the code is too large
/// for it, the code is in a temporary file instead.
pub(crate) fn run_with_node(
    code: &str,
    arguments: &[String],
    variables: &[Variable],
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let bootstrap = format!("{}{BOOTSTRAP}", node_prelude());
    let mut command = node();
    command.envs(
        variables
            .iter()
            .map(|variable| (variable.name, &variable.value)),
    );
    command
        .args(["--input-type=module", "-e", &bootstrap, "--"])
        .args(arguments);
    for (number, part) in parts(code).enumerate() {
        command.env(format!("ASTERION_RUN_CODE_{number}"), part);
    }
    match start(&mut command, replace)? {
        Started::Ended(code) => Ok(code),
        Started::Not(error) if error.kind() == ErrorKind::NotFound => node_error(error, err),
        Started::Not(_) => run_with_file(code, arguments, variables, replace, err),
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

/// The first version of Node that knows everything that is used here.
const OLDEST_NODE: (u32, u32) = (20, 11);

/// Whether this version of Node, such as `18.19.1`, comes before `OLDEST_NODE`. One that is written in
/// another way is tried. The bootstrap makes the same comparison in JavaScript so that no extra
/// process has to ask Node for its version.
#[cfg(test)]
fn is_older(version: &str) -> bool {
    let mut numbers = version.split('.').map(str::parse);
    let (Some(Ok(first)), Some(Ok(second))) = (numbers.next(), numbers.next()) else {
        return false;
    };
    (first, second) < OLDEST_NODE
}

/// Node, without its arguments.
fn node() -> Command {
    Command::new("node")
}

/// A string as JavaScript writes it, for a path that goes into a script.
fn quoted(text: &str) -> String {
    let mut written = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => written.push_str("\\\""),
            '\\' => written.push_str("\\\\"),
            control if control < ' ' => {
                let _infallible = write!(written, "\\u{:04x}", u32::from(control));
            }
            other => written.push(other),
        }
    }
    written.push('"');
    written
}

/// The script that runs the code in a temporary file after the prelude.
fn file_script(code: &Path) -> String {
    let code = quoted(&code.to_string_lossy());
    format!(
        "{prelude}import {{ unlinkSync as asterionUnlink }} from \"fs\";
const asterionCode = {code};
try {{ asterionUnlink(process.argv[1]); }} catch {{}}
process.on(\"exit\", () => {{ try {{ asterionUnlink(asterionCode); }} catch {{}} }});
await import(asterionCode);
",
        prelude = node_prelude()
    )
}

/// Runs JavaScript from a temporary file. Node removes the file once the program starts, so a
/// signal or a kill leaves nothing behind then. A program that cannot be loaded does.
fn run_with_file(
    code: &str,
    arguments: &[String],
    variables: &[Variable],
    replace: Replace,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let code_file = disk::temporary("asterion", code.as_bytes())?;
    let script = file_script(&code_file);
    let file = disk::temporary("asterion-run", script.as_bytes())?;
    let mut command = node();
    command.arg(&file).args(arguments);
    command.env("ASTERION_RUN_SCRIPT", &code_file);
    command.envs(
        variables
            .iter()
            .map(|variable| (variable.name, &variable.value)),
    );
    let started = start(&mut command, replace);
    // Nothing else removes the files if Node did not start, or did not load the program.
    remove_temporary(&file)?;
    remove_temporary(&code_file)?;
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
         https://nodejs.org. Native programs do not need it: `targets = [\"native\"]` under \
         `[package]` in `asterion.toml` says that a package is only for these"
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

#[cfg(test)]
mod tests {
    use super::{OLDEST_NODE, is_older, node_prelude};

    // [PKG-03]
    #[test]
    fn an_old_node_is_known_by_its_version() {
        for old in ["12.22.9", "18.19.1", "20.10.0"] {
            assert!(is_older(old), "{old}");
        }
        for new in ["20.11.0", "20.19.2", "22.0.0", "26.1.0", "", "nightly"] {
            assert!(!is_older(new), "{new}");
        }
    }

    // [PKG-03]
    #[test]
    fn the_bootstrap_says_which_node_it_needs() {
        let (major, minor) = OLDEST_NODE;
        let script = node_prelude();
        assert!(script.contains(&format!("Node {major}.{minor} or later")));
        assert!(script.contains("`node` is "));
        assert!(script.contains("https://nodejs.org. Native programs do not need it"));
        assert!(script.contains("MODULE_TYPELESS_PACKAGE_JSON"));
    }
}
