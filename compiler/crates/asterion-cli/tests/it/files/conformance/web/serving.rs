//! Programs that serve until the test ends, on either target.

use std::io::{BufRead, BufReader, Read};
use std::process::{Child, ChildStderr, ChildStdout, Command, Stdio};

use crate::files::conformance::same;
use crate::files::conformance::tls;

/// The targets that a server is tested on.
pub(super) const TARGETS: [&str; 2] = ["javascript", "native"];

/// A program that serves, which is killed when the test ends.
pub(super) struct Serving {
    process: Child,
    output: BufReader<ChildStdout>,
    problems: ChildStderr,
    /// The port in the first line that it printed, which is its address.
    pub(super) port: String,
}

impl Serving {
    /// Ends the program, and gives back what it wrote to its standard error output.
    pub(super) fn problems(mut self) -> String {
        drop(self.process.kill());
        let mut text = String::new();
        self.problems.read_to_string(&mut text).unwrap();
        text
    }

    /// Ends the program, and gives back the lines that it printed after its address, sorted.
    pub(super) fn printed(mut self) -> Vec<String> {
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

/// Builds `source` for `target`, with the folder of the certificates in place of `CERTS`, starts
/// it, and waits for its first line. A client trusts the root of the tests.
pub(super) fn serving(name: &str, target: &str, source: &str) -> Serving {
    let certificates = tls::certificates();
    let source = source.replace("CERTS", certificates.to_str().unwrap());
    let name = format!("{name}_{target}");
    let place = same::package(&name, &source);
    let built = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["build", "--target", target])
        .arg(&place)
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let mut command = if target == "native" {
        Command::new(place.join("dist").join(&name))
    } else {
        let mut node = Command::new("node");
        node.arg(place.join("dist/main.js"));
        node
    };
    let root = certificates.join("root.pem");
    let mut process = command
        .current_dir(place.join("work"))
        .env("SSL_CERT_FILE", &root)
        .env("NODE_EXTRA_CA_CERTS", &root)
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
pub(super) fn by_node(script: &str, port: &str) -> String {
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
