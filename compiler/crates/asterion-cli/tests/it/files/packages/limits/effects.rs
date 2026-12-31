//! Which system effects of a dependency a program has to allow.

use std::fs;

use crate::files::packages::helpers;
use crate::program;

/// A package whose functions have effects in several ways. `Games` is an effect of its own.
const TITLES: &str = "import std/system/files (Files, FileError)
import std/system/random (Random)

pub fn title(text: String) -> String { text.to_upper() }

pub fn load(path: String) -> String does Files, Fail[FileError] { files.read_text(path)? }

pub fn dice() -> fn() -> usize does Random { fn() Random.bytes(6).len() }

pub type Tools = { roll: fn() -> usize does Random }

pub fn tools() -> Tools { Tools { roll: dice() } }

/// Answers `Random` for `body`, which comes from the caller.
pub fn loaded(body: fn() -> usize does Random) -> usize {
  handle body() { Random.bytes(count) => resume(Array.repeat(6u8, count)) }
}

pub effect Games { fn latest() -> fn() -> usize does Random }

pub fn with_games(body: fn() -> usize does Games) -> usize {
  handle body() { Games.latest() => resume(dice()) }
}

pub trait Shown {
  fn shown(self) -> String
  fn number(self) -> usize does Random { Random.bytes(1).len() }
}

pub type Page = { text: String }
impl Shown for Page { fn shown(self) -> String { self.text } }
";

/// The `asterion.toml` of `titles`, which reads files.
const NATIVE: &str = "[package]\nname = \"titles\"\ntargets = [\"native\"]\n";

/// What `asterion check` says about the program `shop` with this `main`, which allows `titles` this.
fn checked(name: &str, main: &str, allows: &[&str]) -> String {
    let manifest = helpers::allowing(&helpers::manifest("shop", &["titles"]), "titles", allows);
    let folder = helpers::folder_with(
        name,
        &[
            ("shop/asterion.toml", &manifest),
            ("shop/src/main.ast", main),
            ("titles/asterion.toml", NATIVE),
            ("titles/src/lib.ast", TITLES),
        ],
    );
    let output = program::asterion(&["check", folder.join("shop").to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    errors.replace(&format!("{}/", folder.display()), "")
}

/// The effects that the message says are not allowed. `None` if all is well.
fn missing(name: &str, main: &str) -> Option<String> {
    let errors = checked(name, main, &[]);
    if errors == "no problems in 1 file\n" {
        return None;
    }
    let effects = errors.strip_prefix("error[PKG-11]: `titles` uses ");
    let effects = effects
        .and_then(|rest| rest.split_once(", which `allows` in `asterion.toml` does not list\n"));
    let (effects, _) = effects.unwrap_or_else(|| panic!("{errors}"));
    Some(effects.to_owned())
}

// [PKG-11]
#[test]
fn a_package_that_only_calculates_needs_nothing() {
    let main = "import titles\n\nfn main() { print_line(titles.title(\"tea\")) }\n";
    assert_eq!(missing("effects_pure", main), None);
}

// [PKG-11]
#[test]
fn a_message_says_how_the_program_gets_to_an_effect_and_what_allows_it() {
    let main = "import std/system/files (Files, FileError)\nimport titles\n\n\
                fn main() { print_line(first()?) }\n\n\
                fn first() -> String does Files, Fail[FileError] { titles.load(\"tea\")? }\n";
    assert_eq!(
        checked("effects_message", main, &["Random"]),
        "error[PKG-11]: `titles` uses `Files`, which `allows` in `asterion.toml` does not list
 \
         --> shop/asterion.toml:5:1
  |
5 | titles = { path = \"../titles\", allows = [\"Random\"] \
         }
  | ^^^^^^
  |
  = note: `titles.load` has `Files`, and `main` reaches it through \
         `main.first`
  = note: if that is right, write `titles = { path = \"../titles\", allows = \
         [\"Random\", \"Files\"] }`
  = see: asterion doc PKG-11

the check of 1 file failed
"
    );
    let both = checked("effects_message", main, &["Files", "Random"]);
    assert_eq!(both, "no problems in 1 file\n");
}

// [PKG-11]
#[test]
fn what_a_function_gives_counts_and_what_it_gets_does_not() {
    let random = Some("`Random`".to_owned());
    let with = |call: &str| {
        format!(
            "import std/system/random (Random)\nimport titles\n\n\
             fn main() {{ print_line({call}) }}\n\n\
             fn own() -> usize does Random {{ Random.bytes(1).len() }}\n"
        )
    };
    // A function in the result, and one in a field of it.
    assert_eq!(
        missing("effects_result", &with("titles.dice()() + own()")),
        random
    );
    let field = "{ let tools = titles.tools()\n let roll = tools.roll\n roll() + own() }";
    assert_eq!(missing("effects_field", &with(field)), random);
    // The handler gives the result of the operation to the code in it.
    let games = "titles.with_games(fn() 1) + own()";
    assert_eq!(missing("effects_operation", &with(games)), random);
    // The function with `Random` is one of the program, and the package only answers it.
    assert_eq!(
        missing("effects_parameter", &with("titles.loaded(own)")),
        None
    );
}

// [PKG-11]
#[test]
fn a_function_with_code_in_a_trait_belongs_to_the_package_of_the_trait() {
    let main = "import titles (Shown)\n\ntype Mine = { text: String }\n\
                impl Shown for Mine { fn shown(self) -> String { self.text } }\n\n\
                fn main() { print_line(Mine { text: \"tea\" }.number()) }\n";
    assert_eq!(missing("effects_trait", main), Some("`Random`".to_owned()));
}

// [PKG-11]
#[test]
fn a_name_in_the_list_has_to_be_a_system_effect() {
    let main = "import titles\n\nfn main() { print_line(titles.title(\"tea\")) }\n";
    let errors = checked("effects_name", main, &["File"]);
    assert_eq!(
        errors,
        "error[PKG-11]: `File` is not a system effect, so remove it from `allows`
 --> \
         shop/asterion.toml:5:42
  |
5 | titles = { path = \"../titles\", allows = [\"File\"] }
  \
         |                                          ^^^^^^
  |
  = note: did you mean `Files`?
  = \
         see: asterion doc PKG-11
"
    );
    let errors = checked("effects_name", main, &["Games"]);
    assert!(
        errors.contains("  = note: the system effects are `"),
        "{errors}"
    );
}

/// Two dependencies that need `clocks`: `one` uses it, and `other` only has a type of it.
const SHARED: [(&str, &str); 3] = [
    (
        "clocks",
        "import std/time (Clock)\n\npub type Watch = { name: String }\n\n\
         impl Display for Watch { fn display(self) -> String { self.name } }\n\n\
         pub fn millis(_watch: Watch) -> i64 does Clock { Clock.now().to_unix_millis() }\n",
    ),
    (
        "one",
        "import clocks (Watch)\nimport std/time (Clock)\n\n\
         pub fn now() -> i64 does Clock { clocks.millis(Watch { name: \"one\" }) }\n",
    ),
    (
        "other",
        "import clocks (Watch)\n\npub fn watch() -> Watch { Watch { name: \"other\" } }\n",
    ),
];

// [PKG-11], [PKG-12]
#[test]
fn a_line_is_only_about_what_is_reached_through_its_package() {
    let main = "import one\nimport other\n\n\
                fn main() { print_line(\"${other.watch()} ${one.now()}\") }\n";
    let shop = helpers::manifest("shop", &["one", "other"]);
    let shop = helpers::allowing(&shop, "one", &["Clock"]);
    let with_clocks = |name: &str| helpers::manifest(name, &["clocks"]);
    let [clocks, one, other] = SHARED.map(|(_, code)| code);
    let folder = helpers::folder_with(
        "effects_shared",
        &[
            ("shop/asterion.toml", &shop),
            ("shop/src/main.ast", main),
            ("clocks/asterion.toml", &helpers::manifest("clocks", &[])),
            ("clocks/src/lib.ast", clocks),
            (
                "one/asterion.toml",
                &helpers::allowing(&with_clocks("one"), "clocks", &["Clock"]),
            ),
            ("one/src/lib.ast", one),
            ("other/asterion.toml", &with_clocks("other")),
            ("other/src/lib.ast", other),
        ],
    );
    let shop = folder.join("shop");
    for package in ["shop", "one", "other"] {
        let output = program::asterion(&["check", folder.join(package).to_str().unwrap()]);
        assert_eq!(
            String::from_utf8(output.stderr).unwrap(),
            "no problems in 1 file\n"
        );
    }
    let output = program::asterion(&["audit", shop.to_str().unwrap()]);
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "the program uses Clock, Console\n\
         one     has Clock\n          `Clock` is allowed: `main` reaches `one.now`\n\
         clocks  has Clock, and comes with `one`, `other`\n\
         other   has no system effects\n"
    );
    // What the program does with a value of a package that it does not name.
    let main = "import one\nimport other\n\n\
                fn main() { print_line(other.watch().millis()) }\n";
    fs::write(shop.join("src/main.ast"), main).unwrap();
    let output = program::asterion(&["check", shop.to_str().unwrap()]);
    let errors = String::from_utf8(output.stderr).unwrap();
    assert!(!errors.contains("PKG-11"), "{errors}");
}

// [PKG-12]
#[test]
fn audit_says_what_is_allowed_without_need() {
    let main = "import titles\n\nfn main() { print_line(titles.title(\"tea\")) }\n";
    let manifest = helpers::manifest("shop", &["titles"]);
    let manifest = helpers::allowing(&manifest, "titles", &["Files", "Random"]);
    let test = "import titles\n\ntest \"later\" { let _ = titles.dice() }\n";
    let folder = helpers::folder_with(
        "effects_audit",
        &[
            ("shop/asterion.toml", &manifest),
            ("shop/src/main.ast", main),
            ("shop/src/main_test.ast", test),
            ("titles/asterion.toml", NATIVE),
            ("titles/src/lib.ast", TITLES),
        ],
    );
    let shop = folder.join("shop");
    let audit = |more: &[&str]| {
        let arguments = [&["audit", shop.to_str().unwrap()], more].concat();
        let output = program::asterion(&arguments);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    assert_eq!(
        audit(&[]),
        "the program uses Console\n\
         titles  has Files, Random\n          \
         `Files` and `Random` are allowed but not needed: `main` does not use it\n"
    );
    assert_eq!(
        audit(&["--tests"]),
        "the program uses Console\n\
         titles  has Files, Random\n          \
         `Random` is allowed: the test \"later\" in `main_test` reaches `titles.dice`\n          \
         `Files` is allowed but not needed: neither `main` nor a test uses it\n"
    );
}
