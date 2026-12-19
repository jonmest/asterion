//! Tests that random programs compile, run, and come out the same every time.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use super::command;
use crate::files::{self, Repository};

fn arguments(seed: u64, count: usize, out: &Path) -> Vec<String> {
    vec![
        "--seed".to_owned(),
        seed.to_string(),
        "--count".to_owned(),
        count.to_string(),
        "--out".to_owned(),
        out.display().to_string(),
    ]
}

fn asterion_binary(repository: &Repository) -> PathBuf {
    let compiler = repository.path("compiler");
    let output = Command::new(env!("CARGO"))
        .args([
            "build",
            "--quiet",
            "--message-format=json",
            "--locked",
            "--package",
            "asterion-cli",
            "--bin",
            "asterion",
        ])
        .current_dir(&compiler)
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{errors}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    for line in stdout.lines() {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let artifact = value.get("reason").and_then(serde_json::Value::as_str);
        if artifact != Some("compiler-artifact") {
            continue;
        }
        if let Some(path) = value.get("executable").and_then(serde_json::Value::as_str)
            && !path.is_empty()
        {
            return PathBuf::from(path);
        }
    }
    panic!("cargo build did not say where `asterion` is");
}

fn run_and_check(binary: &Path, package: &Path) {
    let mut child = Command::new(binary)
        .arg("run")
        .arg(package)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let mut status = None;
    for _ in 0..500 {
        if let Some(found) = child.try_wait().unwrap() {
            status = Some(found);
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let Some(status) = status else {
        drop(child.kill());
        drop(child.wait());
        panic!(
            "`asterion run` did not end within 5 seconds for {}",
            package.display()
        );
    };
    let mut printed = String::new();
    stdout.read_to_string(&mut printed).unwrap();
    let mut messages = String::new();
    stderr.read_to_string(&mut messages).unwrap();
    assert_eq!(messages, "", "run of {}", package.display());
    assert_eq!(status.code(), Some(0), "run of {}", package.display());
    assert!(
        !printed.is_empty(),
        "run of {} printed nothing",
        package.display()
    );
}

// [TST-06]
#[test]
fn random_programs_compile_run_and_repeat() {
    let repository = Repository::find().unwrap();
    let first = files::temporary_folder(&repository, "random_programs_first").unwrap();
    let second = files::temporary_folder(&repository, "random_programs_second").unwrap();
    command::run(&repository, &arguments(7, 50, &first)).unwrap();
    command::run(&repository, &arguments(7, 50, &second)).unwrap();
    let first_files = files::files_below(&first).unwrap();
    let second_files = files::files_below(&second).unwrap();
    assert_eq!(first_files.len(), 100);
    assert_eq!(first_files, second_files);

    let binary = asterion_binary(&repository);
    let packages: Vec<PathBuf> = (0..50)
        .map(|position| first.join(format!("p{position:03}")))
        .collect();
    thread::scope(|scope| {
        let mut handles = Vec::new();
        for chunk in packages.chunks(7) {
            let binary = &binary;
            handles.push(scope.spawn(move || {
                for package in chunk {
                    run_and_check(binary, package);
                }
            }));
        }
        for handle in handles {
            handle.join().unwrap();
        }
    });
}
