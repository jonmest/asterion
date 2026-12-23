//! Servers of HTTP/2: h2spec, a client that breaks the rules of RFC 9113 and RFC 7541 one after the
//! other. `just h2spec` gets it. Without it, the test passes and `h2spec.txt` in `target/tmp` says
//! that it did not run, because the repository has no programs of others.

use std::path::Path;
use std::process::Command;

use crate::files::folder;
use crate::library::suites::cases::{Answer, Case, Right};
use crate::library::suites::program::{self, Target};
use crate::library::suites::report::{self, Suite};

use super::http::Server;

/// Frames that h2spec sends right after a request on the same stream. The server may have sent its
/// whole answer before, so that the stream is over and what h2spec waits for does not come: the
/// result is another one in each run.
const RACES: [&str; 3] = [
    "http2/5.1.8: closed: Sends a DATA frame after sending RST_STREAM frame",
    "http2/5.1.9: closed: Sends a HEADERS frame after sending RST_STREAM frame",
    "http2/6.9.1.3: Sends multiple WINDOW_UPDATE frames increasing the flow control window to above 2^31-1 on a stream",
];

/// The cases in the report of h2spec, which has the form of `JUnit`, and what came out.
fn results(report: &str) -> Vec<(String, Answer)> {
    let mut results = Vec::new();
    let mut number = 0;
    for part in report.split('<') {
        let field = |name: &str| {
            let (_, after) = part.split_once(&format!("{name}=\""))?;
            Some(after.split_once('"')?.0.replace("&#34;", "\""))
        };
        if part.starts_with("testsuite ") {
            number = 0;
        } else if part.starts_with("testcase ") {
            number += 1;
            let (section, name) = (field("package").unwrap(), field("classname").unwrap());
            let label = format!("{section}.{number}: {name}");
            results.push((label, Answer::Ok(String::new())));
        } else if part.starts_with("failure") || part.starts_with("error") {
            let text = part.split_once('>').map_or("", |(_, text)| text);
            results.last_mut().unwrap().1 = Answer::Refused(text.trim().to_owned());
        }
    }
    results
}

#[test]
fn http_2_in_native_programs() {
    let target = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let tool = target.with_file_name("tools").join("h2spec");
    if !tool.exists() {
        folder::write(
            &target.join("h2spec.txt"),
            "h2spec did not run: `just h2spec` gets it\n",
        );
        return;
    }
    let program = program::build_for("http2", "http", Target::Native);
    let certificates =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/files/conformance/certificates");
    let keys = [
        certificates.join("localhost.pem"),
        certificates.join("key.pem"),
    ];
    let server = Server::start(&program, &[&keys[0], &keys[1]]);
    let (_, port) = server.address.rsplit_once(':').unwrap();
    let report = program.with_file_name("h2spec.xml");
    let ran = Command::new(tool)
        .args([
            "--tls",
            "--insecure",
            "--strict",
            "--port",
            port,
            "--junit-report",
        ])
        .arg(&report)
        .output()
        .unwrap();
    assert!(report.exists(), "{}", String::from_utf8_lossy(&ran.stdout));
    let report = String::from_utf8(folder::read(&report)).unwrap();
    let (cases, answers): (Vec<Case>, Vec<Answer>) = (results(&report).into_iter())
        .map(|(name, answer)| {
            let is_race = RACES.contains(&name.as_str());
            let right = if is_race { Right::Either } else { Right::Taken };
            (Case::new(name, &[], right), answer)
        })
        .unzip();
    let suite = Suite {
        name: "http2",
        in_pages: false,
        cases,
    };
    assert!(suite.cases.len() > 140);
    report::compare(&suite, Target::Native, &answers, &program);
    let result = folder::read(&program.with_file_name("result.txt"));
    folder::write(
        &target.join("h2spec.txt"),
        &String::from_utf8(result).unwrap(),
    );
}
