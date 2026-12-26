//! Starts and ends such programs.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};

use crate::files::conformance::same;
use crate::files::conformance::tls;

/// A program that serves, which is killed when the test ends.
pub(in crate::files::conformance::web) struct Serving {
    process: Child,
    output: BufReader<ChildStdout>,
    problems: ChildStderr,
    /// The port in the first line that it printed, which is its address.
    pub(in crate::files::conformance::web) port: String,
}

impl Serving {
    /// Ends the program, and gives back what it wrote to its standard error output.
    pub(in crate::files::conformance::web) fn problems(mut self) -> String {
        drop(self.process.kill());
        let mut text = String::new();
        self.problems.read_to_string(&mut text).unwrap();
        text
    }

    /// The number of its process.
    pub(in crate::files::conformance::web) fn id(&self) -> u32 {
        self.process.id()
    }

    /// Sends `SIGTERM`.
    pub(in crate::files::conformance::web) fn ask_to_stop(&self) {
        let sent = Command::new("kill")
            .args(["-s", "TERM", &self.process.id().to_string()])
            .status()
            .unwrap();
        assert!(sent.success());
    }

    /// Waits for the end, and gives back the signal that ended the program, and what it wrote to its
    /// standard output and its standard error output.
    pub(in crate::files::conformance::web) fn ended(mut self) -> (Option<i32>, String, String) {
        let (mut printed, mut problems) = (String::new(), String::new());
        self.output.read_to_string(&mut printed).unwrap();
        self.problems.read_to_string(&mut problems).unwrap();
        let status = self.process.wait().unwrap();
        (status.signal(), printed, problems)
    }

    /// Ends the program, and gives back the lines that it printed after its address, sorted.
    pub(in crate::files::conformance::web) fn printed(mut self) -> Vec<String> {
        drop(self.process.kill());
        let mut text = String::new();
        self.output.read_to_string(&mut text).unwrap();
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        lines.sort();
        lines
    }
}

impl Drop for Serving {
    fn drop(&mut self) {
        drop(self.process.kill());
        drop(self.process.wait());
    }
}

/// Builds `source`, with the folder of the certificates in place of `CERTS`, and gives the folder of its package.
fn built(name: &str, source: &str) -> PathBuf {
    let certificates = tls::certificates();
    let source = source.replace("CERTS", certificates.to_str().unwrap());
    let place = same::package(name, &source);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .arg("build")
        .arg(&place)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    place
}

/// What a program wrote until its end.
pub(in crate::files::conformance::web) struct Run {
    pub(in crate::files::conformance::web) printed: String,
    pub(in crate::files::conformance::web) problems: String,
}

impl Run {
    /// Builds `source` as [`serving`] does, and runs it in an empty folder.
    pub(in crate::files::conformance::web) fn of(name: &str, source: &str) -> Self {
        let place = built(name, source);
        let output = Command::new(place.join("dist").join(name))
            .current_dir(place.join("work"))
            .output()
            .unwrap();
        Self {
            printed: String::from_utf8_lossy(&output.stdout).into_owned(),
            problems: String::from_utf8_lossy(&output.stderr).into_owned(),
        }
    }
}

/// Builds `source`, starts it, and waits for its first line. A client trusts the root of the tests.
pub(in crate::files::conformance::web) fn serving(name: &str, source: &str) -> Serving {
    let place = built(name, source);
    let program = Command::new(place.join("dist").join(name));
    started(program, &place)
}

/// The same for a program that may have only `files` files and connections open.
pub(in crate::files::conformance::web) fn serving_with_files(
    name: &str,
    source: &str,
    files: u32,
) -> Serving {
    let place = built(name, source);
    let mut program = Command::new("sh");
    program
        .args(["-c", &format!("ulimit -n {files}; exec \"$0\"")])
        .arg(place.join("dist").join(name));
    started(program, &place)
}

fn started(mut program: Command, place: &Path) -> Serving {
    let root = tls::certificates().join("root.pem");
    let mut process = program
        .current_dir(place.join("work"))
        .env("SSL_CERT_FILE", root)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let problems = process.stderr.take().unwrap();
    let mut output = BufReader::new(process.stdout.take().unwrap());
    let mut address = String::new();
    output.read_line(&mut address).unwrap();
    let port = address.trim_end().rsplit(':').next().unwrap_or("");
    let port = port.to_owned();
    Serving {
        process,
        output,
        problems,
        port,
    }
}

/// Runs `script` with Node, with the port of a server in `PORT` and the folder of the certificates
/// in `CERTS`, and gives back what it printed.
pub(in crate::files::conformance::web) fn by_node(script: &str, port: &str) -> String {
    let ran = Command::new("node")
        .args(["-e", script])
        .env("PORT", port)
        .env("CERTS", tls::certificates())
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr)
    )
}
