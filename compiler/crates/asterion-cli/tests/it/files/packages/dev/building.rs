//! `asterion dev` builds again after a change, and tells the open pages (PKG-22).

use std::fs;
use std::path::Path;

use crate::files::packages::dev::helpers::{self, Dev, Events};

// [PKG-22], [PKG-21]
#[test]
fn a_change_is_built_and_the_page_loads_again() {
    let folder = helpers::package("change");
    let dev = helpers::start(&folder, &[]);
    let port = dev.port;
    first_page(&folder, port);
    let mut events = Events::open(port);
    fs::write(folder.join("src/main.ast"), helpers::program("second one")).unwrap();
    assert_eq!(events.next().0, "reload");
    assert!(
        helpers::get(port, "/dist/main.js")
            .body
            .contains("\"second one\"")
    );
    broken(&folder, &dev, &mut events);

    fs::write(folder.join("src/main.ast"), helpers::program("third")).unwrap();
    assert_eq!(events.next().0, "reload");
    assert!(
        helpers::get(port, "/dist/main.js")
            .body
            .contains("\"third\"")
    );
}

/// What a page gets from the first build of the package in `folder`.
fn first_page(folder: &Path, port: u16) {
    let root = helpers::get(port, "/");
    // The first page of the routes of a page is at `/`.
    assert_eq!(root.status, "HTTP/1.1 200 OK");
    assert!(root.body.contains("src=\"/dist/main.js\""), "{}", root.body);
    let page = helpers::get(port, "/dist/");
    assert!(page.body.contains("src=\"main.js\""), "{}", page.body);
    assert!(page.body.contains("new EventSource"), "{}", page.body);
    // The script is only in what is served.
    let written = fs::read_to_string(folder.join("dist/index.html")).unwrap();
    assert!(!written.contains("EventSource"), "{written}");
    let script = helpers::get(port, "/dist/main.js");
    let head = &script.head;
    assert!(head.contains("content-type: text/javascript"), "{head}");
    assert!(script.body.contains("\"first\""));
}

/// Breaks the program in `folder`, and sees what the page and the terminal get.
fn broken(folder: &Path, dev: &Dev, events: &mut Events) {
    let port = dev.port;
    fs::write(folder.join("src/main.ast"), "fn main( -> Unit {\n").unwrap();
    let (event, data) = events.next();
    assert_eq!(event, "errors");
    assert!(data.contains("main.ast"), "{data}");
    assert!(data.starts_with("error"), "{data}");
    assert!(!data.contains('\u{1b}'), "{data}");
    // The last good build is still served, and the terminal got the same messages.
    assert!(
        helpers::get(port, "/dist/main.js")
            .body
            .contains("\"second one\"")
    );
    assert!(dev.printed().contains(&data), "{}", dev.printed());
    // A page that opens now sees the messages at once.
    assert_eq!(Events::open(port).next(), (event, data));
}

// [PKG-22]
#[test]
fn a_change_to_a_dependency_or_to_its_foreign_code_is_built() {
    let folder = helpers::package("with_dependency");
    let parts = folder.with_file_name("parts");
    fs::create_dir_all(parts.join("src")).unwrap();
    fs::write(
        parts.join("asterion.toml"),
        "[package]\nname = \"parts\"\ntargets = [\"browser\"]\n",
    )
    .unwrap();
    let parts_code = "import std/foreign with IO\n\n\
                      extern \"js\" from \"./parts.js\" {\n  fn word() -> String does IO\n}\n\n\
                      pub fn said() -> String does IO { word() }\n";
    fs::write(parts.join("src/lib.ast"), parts_code).unwrap();
    fs::write(
        parts.join("src/parts.js"),
        "export const word = () => \"one\";\n",
    )
    .unwrap();
    let manifest = "[package]\nname = \"with_dependency\"\ntargets = [\"browser\"]\n\n\
                    [dependencies]\nparts = { path = \"../parts\" }\n\n\
                    [trust]\nforeign = [\"parts\"]\n";
    fs::write(folder.join("asterion.toml"), manifest).unwrap();
    let main = "import std/console with Console\nimport std/foreign with IO\nimport parts\n\n\
                fn main() -> Unit does Console, IO { Console.print_line(parts.said()) }\n";
    fs::write(folder.join("src/main.ast"), main).unwrap();
    let dev = helpers::start(&folder, &[]);
    let port = dev.port;
    assert!(
        helpers::get(port, "/dist/foreign-parts/parts.js")
            .body
            .contains("\"one\"")
    );

    let mut events = Events::open(port);
    fs::write(
        parts.join("src/parts.js"),
        "export const word = () => \"two!\";\n",
    )
    .unwrap();
    assert_eq!(events.next().0, "reload");
    assert!(
        helpers::get(port, "/dist/foreign-parts/parts.js")
            .body
            .contains("\"two!\"")
    );

    // A page of its own is watched as well, and served as it is, with the script.
    fs::write(folder.join("index.html"), "<p>mine</p>\n").unwrap();
    assert_eq!(events.next().0, "reload");
    let page = helpers::get(port, "/").body;
    assert!(
        page.starts_with("<p>mine</p>\n<script>"),
        "{page}"
    );
}
