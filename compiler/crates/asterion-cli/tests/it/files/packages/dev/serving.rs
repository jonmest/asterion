//! What `asterion dev` serves, and what it refuses (PKG-22), and the page of a build (PKG-21).

use std::fs;
use std::net::TcpListener;
use std::path::Path;
use std::process::Command;

use crate::files::packages::dev::helpers;

// [PKG-22]
#[test]
fn a_path_that_leaves_the_folder_is_refused() {
    let folder = helpers::package("leaving");
    fs::write(folder.with_file_name("secret.txt"), "secret").unwrap();
    let dev = helpers::start(&folder, &[]);
    for path in [
        "/../secret.txt",
        "/src/%2e%2e/../secret.txt",
        "/a/./b",
        "/..%5csecret.txt",
    ] {
        let answer = helpers::get(dev.port, path);
        assert_eq!(answer.status, "HTTP/1.1 403 Forbidden", "{path}");
        assert!(!answer.body.contains("secret"), "{path}");
    }
}

// [PKG-22]
#[test]
fn a_file_is_served_with_its_type_and_a_hidden_one_is_not() {
    let folder = helpers::package("serving");
    fs::create_dir_all(folder.join(".git")).unwrap();
    fs::write(folder.join(".git/config"), "hidden").unwrap();
    fs::write(folder.join("style.css"), "p {}").unwrap();
    let dev = helpers::start(&folder, &[]);
    let hidden = helpers::get(dev.port, "/.git/config");
    assert_eq!(hidden.status, "HTTP/1.1 404 Not Found");
    assert!(!hidden.body.contains("hidden"));
    // A page that is not there can still show the messages of a build.
    assert!(hidden.body.contains("EventSource"), "{}", hidden.body);

    let style = helpers::get(dev.port, "/style.css");
    assert_eq!(style.status, "HTTP/1.1 200 OK");
    assert!(
        style.head.contains("content-type: text/css"),
        "{}",
        style.head
    );
    assert!(
        style.head.contains("cache-control: no-store"),
        "{}",
        style.head
    );
    assert_eq!(style.body, "p {}");
    let head = helpers::ask(dev.port, "HEAD /style.css HTTP/1.1\r\n\r\n");
    assert!(head.head.contains("content-length: 4"), "{}", head.head);
    assert_eq!(head.body, "");
    assert_eq!(helpers::get(dev.port, "/src").status, "HTTP/1.1 302 Found");
    let other = helpers::ask(
        dev.port,
        "POST /style.css HTTP/1.1\r\ncontent-length: 0\r\n\r\n",
    );
    assert_eq!(other.status, "HTTP/1.1 405 Method Not Allowed");
    assert_eq!(
        helpers::ask(dev.port, "hello\r\n\r\n").status,
        "HTTP/1.1 400 Bad Request"
    );
}

// [PKG-22]
#[test]
fn an_address_of_the_page_that_is_no_file_is_the_page() {
    let folder = helpers::package("addresses");
    let dev = helpers::start(&folder, &[]);
    let open = |path: &str, accept: &str| {
        let request = format!("GET {path} HTTP/1.1\r\naccept: {accept}\r\n\r\n");
        helpers::ask(dev.port, &request)
    };
    let page = open("/notes/3?show=text", "text/html,*/*");
    assert_eq!(page.status, "HTTP/1.1 200 OK");
    let script = "src=\"/dist/main.js\"";
    assert!(page.body.contains(script), "{}", page.body);
    // What a page asks for itself, a file that is missing, and what is hidden are not there.
    for (path, accept) in [
        ("/notes/3", "*/*"),
        ("/notes/a.png", "text/html"),
        ("/.git/config", "text/html"),
    ] {
        assert_eq!(
            open(path, accept).status,
            "HTTP/1.1 404 Not Found",
            "{path}"
        );
    }
    fs::write(folder.join("index.html"), "<title>Own</title>").unwrap();
    let own = open("/notes/3", "text/html");
    assert!(own.body.contains("<title>Own</title>"), "{}", own.body);
}

#[cfg(unix)]
// [PKG-22]
#[test]
fn a_link_that_leads_out_of_the_folder_is_refused() {
    use std::os::unix::fs::symlink;

    let folder = helpers::package("linking");
    let outside = folder.with_file_name("linking_outside.txt");
    fs::write(&outside, "secret").unwrap();
    symlink(&outside, folder.join("link.txt")).unwrap();
    let dev = helpers::start(&folder, &[]);
    let answer = helpers::get(dev.port, "/link.txt");
    assert_eq!(answer.status, "HTTP/1.1 403 Forbidden");
    assert!(!answer.body.contains("secret"));
}

// [PKG-22]
#[test]
fn a_port_that_is_taken_or_a_workspace_is_refused() {
    let folder = helpers::package("taken");
    let taken = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["dev", folder.to_str().unwrap(), "--port", &port])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert_eq!(
        errors,
        format!("another program uses the port {port}: choose another one with `--port`\n")
    );

    let workspace = helpers::package("dev_workspace");
    fs::write(
        workspace.join("asterion.toml"),
        "[workspace]\npackages = [\"a\"]\n",
    )
    .unwrap();
    fs::create_dir_all(workspace.join("a/src")).unwrap();
    fs::write(
        workspace.join("a/asterion.toml"),
        "[package]\nname = \"a\"\ntargets = [\"browser\"]\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
        .args(["dev", workspace.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(
        errors.ends_with("is a workspace, and `asterion dev` needs one of its packages\n"),
        "{errors}"
    );
}

// [PKG-21]
#[test]
fn a_build_writes_a_page_unless_the_package_has_one() {
    let folder = helpers::package("own_page");
    let build = |folder: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_asterion"))
            .args(["build", folder.to_str().unwrap()])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(0));
    };
    build(&folder);
    let page = fs::read_to_string(folder.join("dist/index.html")).unwrap();
    assert!(page.contains("<title>own_page</title>"), "{page}");
    assert!(page.contains("<main id=\"app\"></main>"), "{page}");
    let record = fs::read_to_string(folder.join("dist/build.json")).unwrap();
    assert!(record.contains("\"index.html\": \""), "{record}");

    fs::write(folder.join("index.html"), "<p>mine</p>\n").unwrap();
    build(&folder);
    assert!(!folder.join("dist/index.html").exists());
    assert_eq!(
        fs::read_to_string(folder.join("index.html")).unwrap(),
        "<p>mine</p>\n"
    );
}
