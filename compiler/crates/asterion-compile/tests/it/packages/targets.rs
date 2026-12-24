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

const FILES: &str = "import std/system/files with Files\n\n\
                     pub fn there(path: String) -> Bool does Files {\n  \
                     Files.info(path).is_ok()\n}\n";

const PAGE: &str = "import std/foreign with IO\n\n\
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
    let imported = "import std/async with Async\nimport std/net/http with HttpServer\n\n\
                    pub fn start() -> Unit does HttpServer, Async { let _ = HttpServer.serve(\"a:1\", []) }\n";
    let qualified = "import std/async with Async\nimport std/net/http\n\n\
                     pub fn start() -> Unit does http.HttpServer, Async {\n  \
                     let _ = http.HttpServer.serve(\"a:1\", [])\n}\n";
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

// [PKG-03], [PRG-20]
#[test]
fn an_api_with_derived_calls_works_everywhere() {
    let api = "import std/net/remote with Api\n\n\
               pub effect Notes {\n  fn count() -> i32\n} deriving (Remote)\n\n\
               pub fn api() -> Api { Api { path: \"/api/notes\", version: \"1\" } }\n";
    let found = problems(package(&[Native, Browser], &[], &[("lib", api)]));
    assert_eq!(found, [""; 0]);
}

// [PKG-03]
#[test]
fn a_module_of_the_library_that_needs_a_target_is_in_the_table() {
    let target = |module: &str, effect: Option<&str>| {
        let mut rows = OnlyOn::ALL.iter();
        let row = rows.find(|row| row.module == module && row.effect == effect);
        row.map(|row| row.target)
    };
    let modules: Vec<_> = library().collect();
    let whole = Library::new();
    for row in OnlyOn::ALL {
        assert!(whole.has_module(row.module), "{row:?}");
        assert!(
            row.effect
                .is_none_or(|effect| whole.has(row.module, effect)),
            "{row:?}"
        );
    }
    // A module of a folder without a row of its own is there wherever the index of the folder is.
    let is_index = |folder: &&str| {
        let mut found = modules.iter().filter(|(module, _)| module == folder);
        found.any(|(_, text)| text.contains("\npub import "))
    };
    let index_of = |module: &str| {
        let mut folders = module
            .match_indices('/')
            .rev()
            .filter_map(|(end, _)| module.get(..end));
        folders.find(is_index).unwrap_or(module).to_owned()
    };
    for (module, text) in &modules {
        let has = target(module, None).or_else(|| target(&index_of(module), None));
        let imports = text.lines().filter_map(|line| line.strip_prefix("import "));
        for import in imports.filter_map(|line| line.split_whitespace().next()) {
            let needed = target(import, None);
            assert!(
                needed.is_none() || has == needed,
                "`{module}` imports `{import}`, so it belongs in the table of `[PKG-03]` too"
            );
        }
    }
}
