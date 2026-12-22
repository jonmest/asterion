//! Layers of a package.

use crate::files::packages::helpers::{self, manifest};
use crate::files::run::run;
use crate::program;

/// A manifest with the layers that `layers` lists.
fn layered(name: &str, layers: &str) -> String {
    format!("[package]\nname = \"{name}\"\ntargets = [\"browser\"]\n\n[layers]\n{layers}")
}

/// A dependency `money` and one called `numbers`, which are used by the layer tests.
fn plain_dependencies(files: &mut Vec<(String, String)>) {
    files.push(("money/asterion.toml".to_owned(), manifest("money", &[])));
    files.push((
        "money/src/lib.ast".to_owned(),
        "pub fn cents() -> i32 { 100 }\n".to_owned(),
    ));
    files.push(("numbers/asterion.toml".to_owned(), manifest("numbers", &[])));
    files.push((
        "numbers/src/lib.ast".to_owned(),
        "pub fn one() -> i32 { 1 }\n".to_owned(),
    ));
}

// [PKG-09]
#[test]
fn a_layer_imports_from_a_layer_that_it_uses() {
    let manifest = layered(
        "shop",
        "domain = { modules = [\"domain\"], uses = [] }\n\
         app = { modules = [\"app\"], uses = [\"domain\"] }\n",
    );
    let folder = helpers::folder_with(
        "packages_layers_allowed",
        &[
            ("shop/asterion.toml", &manifest),
            (
                "shop/src/main.ast",
                "import app\nimport domain\nimport std/console with Console\n\n\
                 fn main() -> Unit does Console { Console.print_line(\"${app.answer()} ${domain.base()}\") }\n",
            ),
            ("shop/src/domain.ast", "pub fn base() -> i32 { 40 }\n"),
            (
                "shop/src/app.ast",
                "import domain with base\n\npub fn answer() -> i32 { base() + 2 }\n",
            ),
        ],
    );
    let outcome = run(&folder.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.output, "42 40\n");
    assert_eq!(outcome.code, Some(0));
}

// [PKG-09]
#[test]
fn a_layer_cannot_import_a_layer_that_it_does_not_use() {
    let manifest = layered(
        "shop",
        "domain = { modules = [\"domain\"], uses = [] }\n\
         app = { modules = [\"app\"], uses = [\"domain\"] }\n",
    );
    let errors = helpers::problem(
        "packages_layers_uses",
        &[
            ("shop/asterion.toml", &manifest),
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/app.ast", "pub fn answer() -> i32 { 1 }\n"),
            (
                "shop/src/domain.ast",
                "import app with answer\n\npub fn base() -> i32 { answer() }\n",
            ),
        ],
    );
    assert!(
        errors.contains("error[PKG-09]: the layer `domain` cannot import from the layer `app`"),
        "{errors}"
    );
}

// [PKG-09]
#[test]
fn a_layer_imports_only_dependencies_that_it_lists() {
    let manifest = "[package]\nname = \"shop\"\n\n\
                    [dependencies]\nmoney = { path = \"../money\" }\n\
                    numbers = { path = \"../numbers\" }\n\n\
                    [layers]\n\
                    domain = { modules = [\"domain\"], uses = [], packages = [\"numbers\"] }\n"
        .to_owned();
    let mut files = vec![
        ("shop/asterion.toml".to_owned(), manifest),
        (
            "shop/src/main.ast".to_owned(),
            "fn main() -> Unit {}\n".to_owned(),
        ),
        (
            "shop/src/domain.ast".to_owned(),
            "import money\n\npub fn base() -> i32 { money.cents() }\n".to_owned(),
        ),
    ];
    plain_dependencies(&mut files);
    let borrowed: Vec<_> = files
        .iter()
        .map(|(path, content)| (path.as_str(), content.as_str()))
        .collect();
    let errors = helpers::problem("packages_layers_packages", &borrowed);
    assert!(
        errors.contains("error[PKG-09]: the layer `domain` cannot import the dependency `money`"),
        "{errors}"
    );
}

// [PKG-09]
#[test]
fn every_module_belongs_to_a_layer() {
    let manifest = layered("shop", "domain = { modules = [\"domain\"], uses = [] }\n");
    let errors = helpers::problem(
        "packages_layers_missing",
        &[
            ("shop/asterion.toml", &manifest),
            ("shop/src/main.ast", "fn main() -> Unit {}\n"),
            ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
            ("shop/src/billing.ast", "pub fn bill() -> i32 { 2 }\n"),
        ],
    );
    assert!(
        errors.contains("error[PKG-09]: the module `billing` is in no layer"),
        "{errors}"
    );
}

// [PKG-09]
#[test]
fn only_a_layer_with_foreign_may_contain_extern_declarations() {
    let forbidden = {
        let manifest = layered(
            "shop",
            "domain = { modules = [\"domain\"], uses = [] }\n\
             adapters = { modules = [\"adapters\"], uses = [\"domain\"] }\n",
        );
        helpers::problem(
            "packages_layers_no_foreign",
            &[
                ("shop/asterion.toml", &manifest),
                ("shop/src/main.ast", "fn main() -> Unit {}\n"),
                ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
                (
                    "shop/src/adapters.ast",
                    "extern \"js\" from \"./page.js\" { fn now() -> i64 does IO }\n",
                ),
            ],
        )
    };
    assert!(
        forbidden
            .contains("error[PKG-09]: the layer `adapters` cannot contain `extern` declarations"),
        "{forbidden}"
    );
    let allowed = {
        let manifest = layered(
            "shop",
            "domain = { modules = [\"domain\"], uses = [] }\n\
             adapters = { modules = [\"adapters\"], uses = [\"domain\"], foreign = true }\n",
        );
        helpers::folder_with(
            "packages_layers_foreign",
            &[
                ("shop/asterion.toml", &manifest),
                ("shop/src/main.ast", "fn main() -> Unit {}\n"),
                ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
                (
                    "shop/src/adapters.ast",
                    "import std/foreign with IO\n\n\
                     extern \"js\" from \"./page.js\" { fn now() -> i64 does IO }\n\n\
                     pub fn gate() -> Unit does IO { let _ = now() }\n",
                ),
                ("shop/src/page.js", "export const now = () => 1;\n"),
            ],
        )
    };
    let outcome = run(&allowed.join("shop"));
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.code, Some(0));
}

// [PKG-09]
#[test]
fn a_module_in_no_layer_has_no_extern_declarations() {
    let manifest = layered(
        "shop",
        "adapters = { modules = [\"adapters\"], uses = [], foreign = true }\n",
    );
    let found = helpers::problem(
        "packages_layers_foreign_in_main",
        &[
            ("shop/asterion.toml", &manifest),
            (
                "shop/src/main.ast",
                "extern \"js\" from \"./page.js\" { fn now() -> i64 does IO }\n\n\
                 fn main() -> Unit {}\n",
            ),
            ("shop/src/adapters.ast", "pub fn gate() -> i32 { 1 }\n"),
        ],
    );
    let wanted = "error[PKG-09]: this module is in no layer, so it cannot contain `extern` \
                  declarations";
    assert!(found.contains(wanted), "{found}");
}

// [PKG-09]
#[test]
fn main_and_test_files_import_from_every_layer() {
    let manifest = layered(
        "shop",
        "domain = { modules = [\"domain\"], uses = [] }\n\
         app = { modules = [\"app\"], uses = [\"domain\"] }\n\
         adapters = { modules = [\"adapters\"], uses = [\"domain\", \"app\"], foreign = true }\n",
    );
    let imports = "import domain\nimport app\nimport adapters\n";
    let folder = helpers::folder_with(
        "packages_layers_edges",
        &[
            ("shop/asterion.toml", &manifest),
            (
                "shop/src/main.ast",
                &format!(
                    "{imports}fn main() -> Unit {{ let _ = domain.base() + app.answer() + adapters.gate() }}\n"
                ),
            ),
            (
                "shop/src/all_test.ast",
                &format!(
                    "{imports}test \"from every layer\" {{ assert(domain.base() + app.answer() + adapters.gate() == 4) }}\n"
                ),
            ),
            ("shop/src/domain.ast", "pub fn base() -> i32 { 1 }\n"),
            (
                "shop/src/app.ast",
                "import domain with base\n\npub fn answer() -> i32 { base() }\n",
            ),
            (
                "shop/src/adapters.ast",
                "import app with answer\nimport domain with base\n\n\
                 pub fn gate() -> i32 { base() + answer() }\n",
            ),
        ],
    );
    let shop = folder.join("shop");
    let output = program::asterion(&["test", shop.to_str().unwrap()]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "ok all_test: from every layer\n1 of 1 tests passed\n"
    );
    let outcome = run(&shop);
    assert_eq!(outcome.errors, "");
    assert_eq!(outcome.code, Some(0));
}
