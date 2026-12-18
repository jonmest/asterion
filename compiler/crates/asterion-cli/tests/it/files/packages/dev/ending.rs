//! Ctrl-C ends `asterion dev`, and it leaves nothing behind (PKG-22).

use std::env;
use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

use crate::files::packages::dev::helpers::{self, DEADLINE, Events};

/// The paths of the files in `folder` and in the folders in it, sorted.
fn listed(folder: &Path) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(next) = folders.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let inside = path.strip_prefix(folder).unwrap();
                found.push(inside.to_str().unwrap().to_owned());
            }
        }
    }
    found.sort();
    found
}

// [PKG-22]
#[test]
fn ctrl_c_ends_it_and_frees_the_port() {
    let folder = helpers::package("ending");
    let mut dev = helpers::start(&folder, &[]);
    let _page = Events::open(dev.port);
    assert_eq!(
        helpers::get(dev.port, "/dist/main.js").status,
        "HTTP/1.1 200 OK"
    );
    let id = dev.child.id();
    let sent = Command::new("kill")
        .args(["-s", "INT", &id.to_string()])
        .status()
        .unwrap();
    assert!(sent.success());
    let step = Duration::from_millis(10);
    let mut status = None;
    for _ in 0..DEADLINE.as_millis() / step.as_millis() {
        status = dev.child.try_wait().unwrap();
        if status.is_some() {
            break;
        }
        sleep(step);
    }
    assert!(status.is_some(), "asterion dev did not end");
    // The port is free at once, also with a page that was still connected.
    TcpListener::bind(("127.0.0.1", dev.port)).unwrap();
    assert_eq!(
        listed(&folder),
        [
            "asterion.toml",
            "dist/build.json",
            "dist/index.html",
            "dist/main.js",
            "dist/package.json",
            "src/main.ast"
        ]
    );
    let temporary = fs::read_dir(env::temp_dir()).unwrap();
    let mut names =
        temporary.map(|entry| entry.unwrap().file_name().into_string().unwrap_or_default());
    assert!(!names.any(|name| name.contains(&id.to_string()) && name.contains("asterion")));
}
