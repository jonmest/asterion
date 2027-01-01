//! What a package cannot use, because one of its targets does not have it (PKG-03).

use asterion_compile::PackageTarget::{Browser, Native};
use asterion_compile::{
    Compilation, Dependency, Library, Origin, Package, PackageTarget, PackageTargets, Source, Used,
    library,
};
use asterion_spec::OnlyOn;

use crate::program;

/// A package with these modules.
fn package(targets: &[PackageTarget], browser: &[&str], modules: &[(&str, &str)]) -> Package {
    let sources = modules.iter().map(|(module, text)| Source {
        path: format!("{module}.ast"),
        module: (*module).to_owned(),
        text: (*text).to_owned(),
        origin: Origin::Source,
    });
    Package {
        name: Some("shop".to_owned()),
        targets: PackageTargets {
            targets: targets.to_vec(),
            browser_modules: browser.iter().map(ToString::to_string).collect(),
        },
        sources: sources.collect(),
        ..Package::default()
    }
}

fn problems(package: Package) -> Vec<String> {
    let compilation: Compilation = program::compile_packages(vec![package]);
    program::problems(&compilation)
}

const FILES: &str = "import std/system/files (Files)\n\n\
                     pub fn there(path: String) -> Bool does Files {\n  \
                     Files.info(path).is_ok()\n}\n";

const PAGE: &str = "import std/foreign (IO)\n\n\
                    extern \"js\" from \"./page.js\" { pub fn show(text: String) -> Unit does IO }\n";

// [PKG-03]
#[test]
fn a_module_that_a_target_does_not_have_is_an_error_at_its_import() {
    assert_eq!(
        problems(package(&[Native], &[], &[("lib", FILES)])),
        [""; 0]
    );
    assert_eq!(
        problems(package(&[Browser], &[], &[("lib", FILES)])),
        [
            "lib.ast:1 error[PKG-03] `std/system/files` works only in native programs, and this module is for the browser"
        ]
    );
    assert_eq!(
        problems(package(&[Native, Browser], &[], &[("lib", FILES)])),
        [
            "lib.ast:1 error[PKG-03] `std/system/files` works only in native programs, and this module is for native programs and the browser"
        ]
    );
}

// [PKG-03]
#[test]
fn an_effect_that_a_target_does_not_have_is_an_error_wherever_it_is_named() {
    let imported = "import std/async (Async)\nimport std/net/http (HttpServer)\nimport std/observe/log (Log)\n\n\
                    pub fn start() -> Unit does HttpServer, Async, Log { let _ = http.serve(\"a:1\", fn(_) http.empty()) }\n";
    let qualified = "import std/async (Async)\nimport std/net/http\nimport std/observe/log (Log)\n\n\
                     pub fn start() -> Unit does http.HttpServer, Async, Log {\n  \
                     let _ = http.serve(\"a:1\", fn(_) http.empty())\n}\n";
    for code in [imported, qualified] {
        assert_eq!(problems(package(&[Native], &[], &[("lib", code)])), [""; 0]);
        let found = problems(package(&[Browser], &[], &[("lib", code)]));
        let message = "error[PKG-03] `HttpServer` works only in native programs, and this module is for the browser";
        assert!(
            !found.is_empty() && found.iter().all(|problem| problem.contains(message)),
            "{found:?}"
        );
    }
}

// [PKG-03]
#[test]
fn a_page_that_starts_a_server_has_an_error_at_the_call() {
    let served = "import std/net/http\nimport std/observe/log\n\n\
                  fn main() {\n  with log.ignored\n  http.serve(\"a:1\", fn(_) http.empty())?\n}\n";
    assert_eq!(
        problems(package(&[Browser], &[], &[("main", served)])),
        [
            "main.ast:6 error[PKG-03] this program is built for the browser, which has no `HttpServer`, and `http.serve` needs it"
        ]
    );
    assert_eq!(
        problems(package(&[Native], &[], &[("main", served)])),
        [""; 0]
    );
}

// [PKG-03]
#[test]
fn functions_of_javascript_are_only_for_the_browser() {
    assert_eq!(
        problems(package(&[Browser], &[], &[("lib", PAGE)])),
        [""; 0]
    );
    assert_eq!(
        problems(package(&[Native], &[], &[("lib", PAGE)])),
        [
            "lib.ast:1 error[PKG-03] `std/foreign` works only in the browser, and this module is for native programs",
            "lib.ast:3 error[PKG-03] a function of JavaScript works only in the browser, and this module is for native programs"
        ]
    );
}

/// The notes of the messages when a service imports the module `path` of a page.
fn notes_for_a_service(path: &str) -> Vec<String> {
    let show = "import page_files\n\npub fn shown() -> i32 { page_files.count() }\n";
    let page = [
        ("app", "pub fn title() -> String { \"Shop\" }\n"),
        (
            "main",
            "import show\n\nfn main() -> Unit { let _ = show.shown() }\n",
        ),
        (
            "page_files",
            "extern \"js\" from \"./page.js\" { pub fn count() -> i32 does () }\n",
        ),
        ("show", show),
    ];
    let mut service = package(
        &[Native],
        &[],
        &[("main", &format!("import shop_page/{path}\n"))],
    );
    service.dependencies.push(Dependency {
        name: "shop_page".to_owned(),
        package: 1,
        used: Used::Everywhere,
    });
    let mut page = package(&[Browser], &[], &page);
    page.name = Some("shop_page".to_owned());
    let compilation = program::compile_packages(vec![service, page]);
    let errors = compilation.diagnostics.iter();
    let errors = errors.filter(|diagnostic| diagnostic.report().message().contains("works only"));
    let notes = errors.map(|diagnostic| diagnostic.report().notes().to_vec());
    notes.flatten().collect()
}

// [PKG-03]
#[test]
fn a_module_of_a_page_that_a_service_could_use_names_the_lines_for_the_page() {
    assert_eq!(
        notes_for_a_service("app"),
        [
            "only `main`, `page_files`, `show` of `shop_page` need the browser: write \
             `targets = [\"native\", \"browser\"]` and \
             `browser_modules = [\"main\", \"page_files\", \"show\"]` under `[package]` in the \
             `asterion.toml` of `shop_page`"
        ]
    );
    assert_eq!(notes_for_a_service("show"), [""; 0]);
}

// [PKG-03]
#[test]
fn a_module_for_the_browser_can_only_be_imported_by_others_like_it() {
    let words = ("words", "import screen\n\npub fn one() -> i32 { 1 }\n");
    let modules = [("screen/page", PAGE), ("screen", "import words\n"), words];
    let found = problems(package(&[Native, Browser], &["screen"], &modules[..1]));
    assert_eq!(found, [""; 0], "what is below the name belongs to it");
    let found = problems(package(&[Native, Browser], &["screen"], &modules));
    assert!(
        found.iter().any(|problem| problem
            == "words.ast:1 error[PKG-03] `screen` works only in the browser, and this module is for native programs and the browser"),
        "{found:?}"
    );
}

// [PKG-03]
#[test]
fn a_dependency_has_every_target_of_the_module_that_imports_it() {
    let with_ui = |targets: &[PackageTarget], ui: &[PackageTarget]| {
        let main = (
            "main",
            "import ui\n\npub fn two() -> i32 { ui.one() + 1 }\n",
        );
        let mut shop = package(targets, &[], &[main]);
        shop.dependencies = vec![Dependency {
            name: "ui".to_owned(),
            package: 1,
            used: Used::Everywhere,
        }];
        let mut ui = package(ui, &[], &[("lib", "pub fn one() -> i32 { 1 }\n")]);
        ui.name = Some("ui".to_owned());
        program::problems(&program::compile_packages(vec![shop, ui]))
    };
    assert_eq!(with_ui(&[Native], &[Native, Browser]), [""; 0]);
    assert_eq!(
        with_ui(&[Native], &[Browser]),
        [
            "main.ast:1 error[PKG-03] `ui` works only in the browser, and this module is for native programs"
        ]
    );
    assert_eq!(
        with_ui(&[Native, Browser], &[Native]),
        [
            "main.ast:1 error[PKG-03] `ui` works only in native programs, and this module is for native programs and the browser"
        ]
    );
}

// [PKG-03], [PRG-20], [PRG-25]
#[test]
fn an_api_works_everywhere() {
    let api = "import std/net/remote (Api, CallProblem, Feed)\n\n\
               pub(pkg) effect Notes {\n  \
               fn count() -> i32 does Fail[CallProblem]\n  \
               fn changes() -> Feed[i32] does Fail[CallProblem]\n}\n\n\
               pub(pkg) let api: Api = remote.api(\"/api/notes\", version: \"1\")\n";
    let index = "pub import notes (Notes)\npub import notes_remote (answer, at)\n";
    let made = asterion_compile::connections(package(&[Native, Browser], &[], &[("notes", api)]));
    let modules = [
        ("lib", index),
        ("notes", api),
        ("notes_remote", &made.connections[0].text),
    ];
    let found = problems(package(&[Native, Browser], &[], &modules));
    assert_eq!(found, [""; 0]);
}

// [PKG-03], [PRG-216]
#[test]
fn a_type_of_a_page_can_be_a_column() {
    let both = |module: &str| problems(package(&[Native, Browser], &[], &[("lib", module)]));
    let found = both(
        "import std/database (FromColumn, ToSql)\nimport std/encoding (Codec)\n\n\
         pub type Status = | Waiting | Paid deriving (Codec, ToSql, FromColumn)\n",
    );
    assert_eq!(found, [""; 0]);
    // A page has no database, and what is for both can have a function for services.
    let clear = "import std/database (Database, DatabaseError, sql)\n\n\
                 pub fn clear() -> Unit does Database, Fail[DatabaseError] {\n  \
                 let _ = database.execute(sql\"delete from notes\")?\n}\n";
    assert_eq!(both(clear), [""; 0]);
    let found = problems(package(&[Browser], &[], &[("lib", clear)]));
    let message = "error[PKG-03] `Database` works only in native programs, and this module is for";
    assert!(
        found.iter().any(|problem| problem.contains(message)),
        "{found:?}"
    );
}

/// A module with a function for services, and one that calls it.
const TOLD: &str = "import std/net/http (HttpStream, Response)\n\n\
                    pub fn told() -> Response does HttpStream {\n  \
                    http.stream_answer(\"text/plain\", fn(out) out.write_text(\"tea\"))\n}\n\n\
                    pub fn twice() -> Response does HttpStream {\n  let _ = told()\n  told()\n}\n";

// [PKG-03]
#[test]
fn an_effect_of_one_target_is_checked_as_every_other_one_in_a_package_for_both() {
    let with = |main: &str, targets: &[PackageTarget]| {
        problems(package(targets, &[], &[("main", main), ("shared", TOLD)]))
    };
    // Whoever calls it says so in its own type, as `twice` does, or handles it.
    let handled = "import std/net/http\nimport shared\n\n\
                   fn main() {\n  with http.without_server\n  let _ = shared.told()\n}\n";
    assert_eq!(with(handled, &[Native, Browser]), [""; 0]);

    let silent = "import std/net/http (Response)\nimport shared\n\n\
                  pub fn plain() -> Response { shared.told() }\n\nfn main() {}\n";
    let found = with(silent, &[Native, Browser]);
    assert!(
        found.len() == 1
            && found
                .iter()
                .all(|problem| problem.contains("error[EFF-06]")),
        "{found:?}"
    );

    let test = "import shared\n\nfn main() {}\n\ntest \"told\" { let _ = shared.told() }\n";
    let found = with(test, &[Native, Browser]);
    assert!(
        found.len() == 1 && found.iter().all(|problem| problem.contains("`HttpStream`")),
        "{found:?}"
    );
}

// [PKG-03]
#[test]
fn a_main_that_needs_what_one_of_its_targets_does_not_have_names_the_call_and_the_effect() {
    let main = "import shared\n\nfn main() { let _ = shared.told() }\n";
    let modules = [("main", main), ("shared", TOLD)];
    let found = program::compile_packages(vec![package(&[Native, Browser], &[], &modules)]);
    let [diagnostic] = &found.diagnostics[..] else {
        panic!("{:?}", found.diagnostics);
    };
    let report = diagnostic.report();
    assert_eq!(
        report.message(),
        "this program is also built for the browser, which has no `HttpStream`, and `shared.told` needs it"
    );
    assert_eq!(
        report.notes(),
        [
            "if it is only a native program, write `targets = [\"native\"]` under `[package]` in its \
             `asterion.toml`",
            "otherwise put a handler of `HttpStream` around `shared.told`"
        ]
    );
}

// [PKG-03]
#[test]
fn a_part_of_a_folder_is_where_the_folder_is() {
    for path in [
        "std/net/grpc/status",
        "std/net/grpc/health/service",
        "std/net/kafka/message",
        "std/database/redis",
        "std/database/redis/memory/store",
    ] {
        let found = problems(package(
            &[Browser],
            &[],
            &[("lib", &format!("import {path}\n"))],
        ));
        let message = format!(
            "lib.ast:1 error[PKG-03] `{path}` works only in native programs, and this module is for the browser"
        );
        assert!(found.contains(&message), "{found:?}");
        let found = problems(package(
            &[Native],
            &[],
            &[("lib", &format!("import {path}\n"))],
        ));
        assert!(
            !found.iter().any(|problem| problem.contains("PKG-03")),
            "{found:?}"
        );
    }
}

// [PKG-03]
#[test]
fn a_module_of_the_library_that_needs_a_target_is_in_the_table() {
    let modules: Vec<_> = library().collect();
    let whole = Library::new();
    for row in OnlyOn::ALL {
        assert!(whole.has_module(row.module), "{row:?}");
        assert!(
            row.effect
                .is_none_or(|effect| whole.has(row.module, effect)),
            "{row:?}"
        );
        // A row says something that the folder of the module does not say already.
        let folder = row.module.rsplit_once('/').map_or("", |(folder, _)| folder);
        let target = OnlyOn::target_of(row.module);
        assert!(
            row.effect.is_some() || OnlyOn::target_of(folder) != target,
            "{row:?}"
        );
    }
    for (module, text) in &modules {
        let imports = text
            .lines()
            .map(|line| line.strip_prefix("pub ").unwrap_or(line))
            .filter_map(|line| line.strip_prefix("import "));
        for import in imports.filter_map(|line| line.split_whitespace().next()) {
            let needed = OnlyOn::target_of(import);
            assert!(
                needed.is_none() || OnlyOn::target_of(module) == needed,
                "`{module}` imports `{import}`, so it belongs in the table of `[PKG-03]` too"
            );
        }
    }
}
