//! Programs that consist of several packages.

use asterion_compile::{
    Compilation, Dependency, Offer, Origin, Package, PackageTargets, Source, Used,
};

use crate::program;

/// Packages start with a line such as `//! package: shop -> shop_api, money`, which names the
/// package and its dependencies. A dependency for tests ends in ` (tests)`. The first one is the
/// program. Files start with `//! file: `.
pub(super) fn compile(text: &str) -> Compilation {
    program::compile_packages(packages(text))
}

pub(super) fn packages(text: &str) -> Vec<Package> {
    let texts: Vec<_> = text.split("//! package: ").skip(1).collect();
    let name = |text: &str| {
        let line = text.lines().next().unwrap();
        let name = line.split_once(" -> ").map_or(line, |(name, _)| name);
        name.trim().to_owned()
    };
    let names: Vec<_> = texts.iter().map(|text| name(text)).collect();
    let packages = texts.iter().map(|text| {
        let (line, files) = text.split_once('\n').unwrap();
        let dependencies = line.split_once(" -> ").map_or("", |(_, names)| names);
        let dependencies = dependencies.split(", ").filter(|name| !name.is_empty());
        let place = |name: &str| names.iter().position(|other| other == name).unwrap();
        let dependencies = dependencies.map(|name| match name.strip_suffix(" (tests)") {
            Some(name) => (name, Used::InTests),
            None => (name, Used::Everywhere),
        });
        let name = name(text);
        let sources = files.split("//! file: ").skip(1).map(|file| {
            let (module, text) = file.split_once('\n').unwrap();
            let origin = if module.starts_with("tests/") {
                Origin::Tests
            } else {
                Origin::Source
            };
            let path = format!("{module}.ast");
            Source {
                module: asterion_compile::module_of_path(&path),
                path: format!("{name}/{path}"),
                text: text.to_owned(),
                origin,
            }
        });
        Package {
            excerpts: Vec::new(),
            dependencies: dependencies
                .map(|(name, used)| Dependency {
                    name: name.to_owned(),
                    package: place(name),
                    used,
                })
                .collect(),
            sources: sources.collect(),
            name: Some(name),
            line: None,
            layers: Vec::new(),
            targets: PackageTargets::default(),
            offers: Vec::new(),
            is_fetched: false,
        }
    });
    packages.collect()
}

pub(super) fn problems(text: &str) -> Vec<String> {
    let compilation = compile(text);
    assert!(compilation.program.is_none());
    program::problems(&compilation)
}

const SHOP: &str = "\
//! package: shop -> money
//! file: main
import money
import money/rates (Rate, double)
import util

fn main() -> Unit {
  let price = money.euros(2)
  let rate: Rate = rates.standard()
  assert(double(rate).percent == 50 && util.own() == 1 && price.cents == 200)
}
//! file: util
pub fn own() -> i32 { 1 }
//! package: money
//! file: lib
import util

pub type Money = { cents: i32 }
pub fn euros(count: i32) -> Money { Money { cents: util.hundred() * count } }
//! file: rates
pub type Rate = { percent: i32 }
pub fn standard() -> Rate { Rate { percent: 25 } }
pub fn double(rate: Rate) -> Rate { Rate { percent: rate.percent * 2 } }
//! file: util
pub(pkg) fn hundred() -> i32 { 100 }
";

// [PKG-05]
#[test]
fn a_package_imports_the_modules_of_a_dependency() {
    let compilation = compile(SHOP);
    assert_eq!(program::problems(&compilation), [""; 0]);
    assert!(compilation.program.unwrap().main.is_some());
}

// [PKG-05]
#[test]
fn a_module_cannot_have_the_name_of_a_dependency() {
    let problems = problems(
        "//! package: shop -> money\n//! file: main\nfn main() -> Unit {}\n\
         //! file: money/rates\npub fn f() -> i32 { 1 }\n\
         //! package: money\n//! file: lib\npub fn g() -> i32 { 1 }\n",
    );
    assert_eq!(
        problems,
        [
            "shop/money/rates.ast:1 error[PKG-05] the module `money` has the same name as the \
             dependency `money`"
        ]
    );
}

// [MOD-31], [PKG-06]
#[test]
fn a_name_that_a_dependency_has_names_the_import_to_write() {
    let compilation = compile(
        "//! package: shop -> shapes\n//! file: main\nimport std/net/http (Square)\n\
         fn one(square: Square, side: Side) -> Unit { paint_twice(1) }\n\
         //! package: shapes\n//! file: lib\npub type Square = { side: i32 }\n\
         //! file: parts\npub type Side = { length: i32 }\n\
         pub fn paint_twice(count: i32) -> i32 { count * 2 }\n\
         pub(pkg) type Hidden = { length: i32 }\n\
         //! package: other\n//! file: lib\npub type Side = { length: i32 }\n",
    );
    let reports = compilation
        .diagnostics
        .iter()
        .map(asterion_diag::Diagnostic::report);
    let hints: Vec<_> = reports
        .flat_map(asterion_diag::Report::hints)
        .map(|hint| hint.message.as_str())
        .collect();
    assert_eq!(
        hints,
        [
            "`Square` is in `shapes`: write `import shapes (Square)`",
            "`Side` is in `shapes/parts`: write `import shapes/parts (Side)` at the top of \
             the file",
            "`paint_twice` is in `shapes/parts`: write `import shapes/parts (paint_twice)` at the top of \
             the file",
        ]
    );
}

// [EXP-39]
#[test]
fn a_trait_of_another_package_has_to_be_named() {
    let compilation = compile(
        "//! package: shop -> shapes\n//! file: main\nfn one(x: i32) -> i32 { x.area() }\n\
         //! package: shapes\n//! file: lib\npub trait Area { fn area(self) -> i32 }\n\
         impl Area for i32 { fn area(self) -> i32 { self } }\n",
    );
    assert!(compilation.program.is_none());
    assert_eq!(
        program::problems(&compilation),
        ["shop/main.ast:1 error[EXP-39] `i32` has no function `area`"]
    );
    let hints: Vec<&str> = compilation
        .diagnostics
        .iter()
        .flat_map(|diagnostic| diagnostic.report().hints())
        .map(|hint| hint.message.as_str())
        .collect();
    assert_eq!(
        hints,
        [
            "the trait `Area` of `shapes` has this function, and this module does not import \
             it: write `import shapes (Area)`"
        ]
    );
}

// [EXP-39]
#[test]
fn a_trait_of_another_package_can_be_named_through_its_module() {
    let compilation = compile(
        "//! package: shop -> shapes\n//! file: main\nimport shapes\n\
         fn one(x: i32) -> i32 { x.area() + shapes.Area.area(x) }\n\
         //! package: shapes\n//! file: lib\npub trait Area { fn area(self) -> i32 }\n\
         impl Area for i32 { fn area(self) -> i32 { self } }\n",
    );
    assert_eq!(program::problems(&compilation), [""; 0]);
    assert!(compilation.program.is_some());
}

// [PKG-06]
#[test]
fn only_pub_declarations_leave_a_package() {
    let problems = problems(
        "//! package: shop -> money\n//! file: main\nimport money (hidden, private)\n\
         fn f() -> i32 { money.hidden() + hidden() + private() + money.Coin { cents: 1 }.cents() }\n\
         //! package: money\n//! file: lib\npub type Coin = { cents: i32 }\n\
         pub(pkg) fn cents(coin: Coin) -> i32 { coin.cents }\n\
         pub(pkg) fn hidden() -> i32 { 1 }\nfn private() -> i32 { 1 }\n\
         //! file: user\nimport lib (hidden)\npub fn f() -> i32 { hidden() }\n",
    );
    assert_eq!(
        problems,
        [
            "shop/main.ast:1 error[PKG-06] `hidden` can be used only in the package that declares \
             it",
            "shop/main.ast:1 error[MOD-10] `private` is private to its module",
            "shop/main.ast:2 error[PKG-06] `hidden` can be used only in the package that declares \
             it",
            "shop/main.ast:2 error[EXP-39] `cents` can be used only in the package that declares \
             `Coin`",
        ]
    );
}

// [EFF-37]
#[test]
fn a_name_for_several_effects_of_another_package_stands_for_them() {
    let problems = problems(
        "//! package: shop -> base\n//! file: main\nimport base (App, Log, Tick, both)\n\
         fn named() -> i32 does App { both() }\n\
         fn plain() -> i32 does Log, Tick { named() }\n\
         fn part() -> i32 does Log { named() }\n\
         //! package: base\n//! file: lib\n\
         pub effect Log { fn write(text: String) -> Unit }\n\
         pub effect Tick { fn now() -> i32 }\n\
         pub effect App = Log, Tick\n\
         pub fn both() -> i32 does App { Log.write(\"a\"); Tick.now() }\n",
    );
    assert_eq!(
        problems,
        [
            "shop/main.ast:4 error[EFF-06] `named` can use the effect `Tick`, but the type of \
             `part` does not say so"
        ]
    );
}

// [TYP-101]
#[test]
fn a_name_for_several_traits_of_another_package_stands_for_them() {
    let base = "//! package: base\n//! file: lib\npub import kept (Kept)\n\
                pub import size (Sized)\n\
                //! file: kept\nimport std/encoding (Codec)\n\
                pub(pkg) trait Kept = Codec + Eq\n\
                //! file: size\npub(pkg) trait Sized { fn size(self) -> i32 }\n\
                pub trait Inner = Sized + Eq\n";
    let good = "//! package: shop -> base\n//! file: main\nimport base (Kept)\n\
                type Order = { order_id: i32 } deriving (Kept(names: \"camelCase\"))\n\
                type Other = { order_id: i32 } deriving (base.Kept)\n\
                fn same[T: base.Kept](one: T) -> Bool { one == one }\n\
                fn f() -> Bool { same(Order { order_id: 1 }) && same(Other { order_id: 1 }) }\n\
                fn text[T: Kept](one: T) -> String { one.encode().debug() }\n\
                fn g() -> String { text(Order { order_id: 1 }) }\n";
    let compilation = compile(&format!("{good}{base}"));
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let bad = "//! package: shop -> base\n//! file: main\nimport base (Inner, Kept)\n\
               type Order = { order_id: i32 } deriving (Eq)\n\
               fn same[T: Kept](one: T) -> Bool { one == one }\n\
               fn f() -> Bool { same(Order { order_id: 1 }) }\n\
               impl Kept for Order {}\n";
    assert_eq!(
        problems(&format!("{bad}{base}")),
        [
            "shop/main.ast:1 error[MOD-08] the module `base` has nothing called `Inner`",
            "shop/main.ast:4 error[TYP-20] `Order` does not implement `Encode`",
            "shop/main.ast:4 error[TYP-20] `Order` does not implement `Decode`",
            "shop/main.ast:5 error[TYP-101] `Kept` is a name for several traits, and a type \
             implements each of them: write `impl Encode for Order`, `impl Decode for Order`, and \
             `impl Eq for Order`",
        ]
    );
}

// [PKG-06]
#[test]
fn a_dependency_of_a_dependency_cannot_be_imported() {
    let problems = problems(
        "//! package: shop -> money\n//! file: main\nimport numbers\nimport numbers/big\nimport money\n\
         fn f() -> i32 { money.one() + numbers.one() + big.many() }\n\
         //! package: money -> numbers\n//! file: lib\nimport numbers\n\
         pub fn one() -> i32 { numbers.one() }\n\
         //! package: numbers\n//! file: lib\npub fn one() -> i32 { 1 }\n\
         //! file: big\npub fn many() -> i32 { 1000 }\n",
    );
    assert_eq!(
        problems,
        [
            "shop/main.ast:1 error[PKG-06] this package does not depend on `numbers`",
            "shop/main.ast:2 error[PKG-06] this package does not depend on `numbers`",
        ]
    );
}

// [PKG-06]
#[test]
fn an_import_of_a_package_that_is_not_a_dependency_says_which_line_to_add() {
    let mut packages = packages(
        "//! package: shop -> money\n//! file: main\nimport numbers\nimport money\n\
         fn f() -> i32 { money.one() + numbers.one() }\n\
         //! package: money -> numbers\n//! file: lib\nimport numbers\n\
         pub fn one() -> i32 { numbers.one() }\n\
         //! package: numbers\n//! file: lib\npub fn one() -> i32 { 1 }\n",
    );
    packages[0].offers.push(Offer {
        name: "numbers".to_owned(),
        entry: "numbers = { path = \"../numbers\" }".to_owned(),
    });
    let compilation = program::compile_packages(packages);
    let notes: Vec<_> = compilation
        .diagnostics
        .iter()
        .flat_map(|diagnostic| diagnostic.report().notes().iter().map(ToString::to_string))
        .collect();
    assert_eq!(
        notes,
        [
            "add the line `numbers = { path = \"../numbers\" }` under `[dependencies]` in the \
          `asterion.toml` of this package"
        ]
    );
}

// [MOD-30]
#[test]
fn assert_panics_is_only_for_tests() {
    let problems = problems(
        "//! package: shop\n//! file: main\nimport std/testing (assert_panics)\n\
         fn main() -> Unit { let _first = assert_panics { 1 } }\n\
         fn helper() -> String { assert_panics(fn() { panic(\"x\") }) }\n\
         test \"fine\" { let _message = assert_panics { panic(\"x\") } }\n",
    );
    assert_eq!(
        problems,
        [
            "shop/main.ast:2 error[MOD-30] `assert_panics` can only be called inside a test",
            "shop/main.ast:3 error[EFF-06] `assert_panics` can only be called inside a test",
        ]
    );
}

// [MOD-30]
#[test]
fn main_cannot_have_the_effect_of_tests() {
    let problems = problems(
        "//! package: shop\n//! file: main\nimport std/testing (Test, assert_panics)\n\
         fn helper() -> String does Test { assert_panics(fn() { panic(\"x\") }) }\n\
         fn main() -> Unit does Test { let _message = helper() }\n\
         fn other() -> Unit { let _message = handle helper() { } }\n",
    );
    assert_eq!(
        problems,
        [
            "shop/main.ast:3 error[MOD-30] `main` cannot have the effect `Test`, which only a test has",
            "shop/main.ast:4 error[EFF-11] this `handle` has no clause for an operation",
        ]
    );
}

// [MOD-25]
#[test]
fn random_cases_are_only_for_tests() {
    let problems = problems(
        "//! package: shop\n//! file: main\nimport std/testing (random_cases)\n\
         fn main() -> Unit { random_cases(1) {} }\n\
         test \"fine\" { random_cases(1) {} }\n",
    );
    assert_eq!(
        problems,
        ["shop/main.ast:2 error[MOD-30] `random_cases` can only be called inside a test"]
    );
}

// [PRG-160]
#[test]
fn a_program_cannot_take_random_values_from_a_seed() {
    let problems = |file: &str, code: &str| {
        program::problems(&compile(&format!(
            "//! package: shop\n//! file: {file}\nimport std/system/random (Random)\n\n{code}\n"
        )))
    };
    let key = "fn key() -> Array[u8] { random.seeded(7) { Random.bytes(32) } }";
    let refused = "`seeded` can only be called inside a test";
    assert_eq!(
        problems("main", key),
        [format!("shop/main.ast:3 error[EFF-06] {refused}")]
    );
    let main = "fn main() { let _key = random.seeded(7) { Random.bytes(32) } }";
    assert_eq!(
        problems("main", main),
        [format!("shop/main.ast:3 error[MOD-30] {refused}")]
    );
    let of_tests =
        "fn key() -> Array[u8] does testing.Test { random.seeded(7) { Random.bytes(32) } }";
    assert_eq!(
        problems("keys_test", &format!("import std/testing\n\n{of_tests}")),
        [""; 0]
    );
    let test = "test \"a roll\" { assert(random.seeded(7) { Random.bytes(6) }.len() == 6) }";
    assert_eq!(problems("main", test), [""; 0]);
}

// [MOD-30]
#[test]
fn assert_panics_can_be_used_in_a_test_file() {
    let compilation = compile(
        "//! package: shop\n//! file: main\npub fn double(count: i32) -> i32 { count * 2 }\n\
         //! file: order_test\nimport std/testing (Test, assert_panics)\n\
         fn expect_stop(body: fn() -> i32) -> String does Test { assert_panics(body) }\n\
         test \"a helper of a test file\" { assert(expect_stop(fn() { panic(\"x\") }).starts_with(\"x\")) }\n",
    );
    let found = program::problems(&compilation);
    assert_eq!(found, Vec::<String>::new());
    assert!(compilation.program.is_some());
}

// [PKG-06]
#[test]
fn the_tests_of_a_dependency_are_not_those_of_the_program() {
    let compilation = compile(
        "//! package: shop -> money\n//! file: main\nimport money\n\
         test \"own\" { assert(money.one() == 1) }\n\
         //! package: money\n//! file: lib\npub fn one() -> i32 { 1 }\n\
         test \"other\" { assert(one() == 1) }\n",
    );
    let program = compilation.program.unwrap();
    let names: Vec<_> = program.tests.iter().map(|test| &*test.name).collect();
    assert_eq!(names, ["own"]);
}

// [TYP-21]
#[test]
fn a_trait_of_another_package_is_not_implemented_for_a_type_of_another_package() {
    let problems = problems(
        "//! package: shop -> money\n//! file: main\nimport money (Coin, Named)\n\
         type Own = { id: i32 }\n\
         impl Named for Own { fn name(self) -> String { \"own\" } }\n\
         impl Named for Coin { fn name(self) -> String { \"coin\" } }\n\
         fn main() -> Unit {}\n\
         //! package: money\n//! file: lib\npub type Coin = { cents: i32 }\n\
         pub trait Named { fn name(self) -> String }\n",
    );
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("shop/main.ast:4 error[TYP-21]"));
}

const WITH_TESTS: &str = "\
//! package: shop -> fake_clock (tests)
//! file: main
fn main() -> Unit {}
pub(pkg) fn inside() -> i32 { 1 }
//! file: order_test
import main
import fake_clock
import tests/helpers

test \"a test file sees what the package sees\" {
  assert(main.inside() + fake_clock.now() + helpers.one() == 9)
}
//! file: tests/helpers
pub fn one() -> i32 { 1 }
//! package: fake_clock
//! file: lib
pub fn now() -> i32 { 7 }
";

// [MOD-03], [PKG-18]
#[test]
fn a_test_file_imports_test_files_and_dependencies_for_tests() {
    let compilation = compile(WITH_TESTS);
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    assert_eq!(compilation.program.unwrap().tests.len(), 1);
}

/// The errors of a program, without its warnings.
fn errors(text: &str) -> Vec<String> {
    let all = problems(text).into_iter();
    all.filter(|problem| problem.contains(" error[")).collect()
}

// [MOD-03]
#[test]
fn only_a_test_file_imports_a_test_file() {
    let text = WITH_TESTS.replace(
        "//! file: tests/helpers",
        "//! file: util\nimport order_test\nimport tests/helpers (one)\n//! file: tests/helpers",
    );
    assert_eq!(
        errors(&text),
        [
            "shop/util.ast:1 error[MOD-03] `order_test` is a test file, and only test files can import it",
            "shop/util.ast:2 error[MOD-03] `tests/helpers` is a test file, and only test files can import it",
        ]
    );
}

// [PKG-18]
#[test]
fn only_a_test_file_imports_a_dependency_for_tests() {
    let text = WITH_TESTS.replace(
        "fn main() -> Unit {}",
        "import fake_clock\n\nfn main() -> Unit {}",
    );
    assert_eq!(
        errors(&text),
        [
            "shop/main.ast:1 error[PKG-18] `fake_clock` is a dependency for tests, and only test files can import it",
        ]
    );
}

// [PKG-12]
#[test]
fn audit_finds_system_effects_inside_the_types_of_public_declarations() {
    let compilation = compile(
        "//! package: shop -> numbers\n\
         //! file: main\nfn main() -> Unit {}\n\
         //! package: numbers\n\
         //! file: lib\n\
         import std/system/files (Files)\n\
         import std/foreign (IO)\n\
         \n\
         pub fn returns() -> fn() -> String does Files {\n\
           fn() -> String does Files { \"\" }\n\
         }\n\
         pub fn takes(_run: fn() -> Unit does IO) -> Unit { () }\n\
         pub let global: fn() -> String does Files = fn() -> String does Files { \"\" }\n\
         fn hidden(_run: fn() -> Unit does Console) -> Unit { () }\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    assert_eq!(compilation.audit.len(), 1);
    assert_eq!(compilation.audit[0].name, "numbers");
    assert_eq!(compilation.audit[0].effects, ["Files"]);
}

// [PKG-11], [PKG-12]
#[test]
fn a_function_has_the_effects_that_it_gives_and_not_those_that_it_gets() {
    let effects_of = |code: &str| {
        let compilation = compile(&format!(
            "//! package: shop -> numbers\n\
             //! file: main\nfn main() -> Unit {{}}\n\
             //! package: numbers\n\
             //! file: lib\n\
             import std/system/files (Files)\n\n\
             pub type Read = fn() -> i32 does Files\n\
             pub type Job = {{ run: Read }}\n\
             pub type Later = Now(Job) | Never\n\
             pub type Use[T] = {{ of: fn(T) -> i32 }}\n\
             pub type Named[T] = {{ name: i32 }}\n\
             pub type Chain[T] = Last | Next(T, Chain[T])\n\
             pub opaque type Handle = {{ run: Read }}\n\
             pub effect Ask {{ fn ask(job: Job) -> i32 }}\n\
             pub effect Get {{ fn get() -> Job }}\n\
             {code}\n"
        ));
        assert_eq!(
            program::problems(&compilation),
            Vec::<String>::new(),
            "{code}"
        );
        compilation.audit[0].effects.join(", ")
    };
    let gives = [
        "pub fn f(job: Job) -> Job { job }",
        "pub fn f(job: Job) -> Later { Now(job) }",
        "pub fn f(job: Job) -> Chain[Option[Job]] { Next(Some(job), Last) }",
        // Whoever calls the function gets its result, and a callback gets its arguments.
        "pub fn f(job: Job) -> fn() -> Job { fn() job }",
        "pub fn f(_run: fn(Job) -> i32) -> i32 { 1 }",
        "pub fn f(_use: Use[Job]) -> i32 { 1 }",
        "pub fn f(_use: Use[Use[fn(Job) -> i32]]) -> i32 { 1 }",
        // An operation gives its arguments to the handler, and its result comes from there.
        "pub fn f(job: Job) -> i32 does Ask { Ask.ask(job) }",
        "pub fn f(_body: fn() -> i32 does Get) -> i32 { 1 }",
        "pub let f: Option[Job] = None",
    ];
    for code in gives {
        assert_eq!(effects_of(code), "Files", "{code}");
    }
    let gets = [
        "pub fn f(_job: Job) -> i32 { 1 }",
        "pub fn f(_job: Later) -> i32 { 1 }",
        "pub fn f(_body: Read) -> i32 { 1 }",
        "pub fn f(_jobs: Chain[Option[Job]]) -> i32 { 1 }",
        "pub fn f(_run: fn(fn(Job) -> i32) -> i32) -> i32 { 1 }",
        "pub fn f() -> Use[Job] { Use { of: fn(_job) 1 } }",
        "pub fn f(_body: fn() -> i32 does Ask) -> i32 { 1 }",
        "pub fn f() -> i32 does Get { let _ = Get.get()\n 1 }",
        // The type parameter is only a mark.
        "pub fn f() -> Named[Job] { Named { name: 1 } }",
        // Only functions of its module can call what is in an `opaque` type.
        "pub fn f(run: kept Read) -> Handle { Handle { run: run } }",
        // Nothing public gives one.
        "fn f(job: Job) -> Job { job }\npub fn g() -> i32 { let _ = f\n 1 }",
    ];
    for code in gets {
        assert_eq!(effects_of(code), "", "{code}");
    }
}

// [PKG-12]
#[test]
fn audit_includes_implementations_for_a_private_alias_of_a_public_type() {
    let compilation = compile(
        "//! package: shop -> numbers\n\
         //! file: main\nimport numbers\nfn main() -> Unit { numbers.work() }\n\
         //! package: numbers -> base\n\
         //! file: lib\n\
         import base (Run)\n\
         import std/system/files (Files)\n\
         import std/foreign (IO)\n\n\
         pub type Work = { value: i32 }\n\
         type Hidden = Work\n\
         impl Run for Hidden {\n\
           fn run(self, work: fn() -> Unit does IO) -> Unit does Files { () }\n\
         }\n\
         pub fn work() -> Unit { () }\n\
         //! package: base\n\
         //! file: lib\n\
         import std/system/files (Files)\n\
         import std/foreign (IO)\n\n\
         pub trait Run {\n\
           fn run(self, work: fn() -> Unit does IO) -> Unit does Files\n\
         }\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let numbers = compilation
        .audit
        .iter()
        .find(|package| package.name == "numbers")
        .unwrap();
    assert_eq!(numbers.effects, ["Files"]);
}

// [PKG-12]
#[test]
fn audit_does_not_count_effects_inside_an_opaque_type() {
    let compilation = compile(
        "//! package: shop -> numbers\n\
         //! file: main\nfn main() -> Unit {}\n\
         //! package: numbers\n\
         //! file: lib\n\
         import std/system/files (Files)\n\n\
         pub opaque type Handle = { f: fn() -> String does Files }\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    assert_eq!(compilation.audit.len(), 1);
    assert_eq!(compilation.audit[0].name, "numbers");
    assert_eq!(compilation.audit[0].effects, Vec::<String>::new());
}

// [PKG-12]
#[test]
fn audit_counts_the_types_that_inherited_functions_use() {
    let compilation = compile(
        "//! package: shop -> numbers, base\n\
         //! file: main\nfn main() -> Unit {}\n\
         //! package: numbers -> base\n\
         //! file: lib\n\
         import base (Make, Take)\n\n\
         pub opaque type Id = i32 deriving (Make)\n\
         pub type Work = { value: i32 }\n\
         impl Take for Work {}\n\
         //! package: base\n\
         //! file: lib\n\
         import std/system/files (Files)\n\
         import std/time (Clock)\n\n\
         pub trait Make {\n\
           type Action\n\
           fn make(self) -> Self.Action\n\
         }\n\
         impl Make for i32 {\n\
           type Action = fn() -> Unit does Files\n\
           fn make(self) -> Self.Action { fn() { () } }\n\
         }\n\
         pub trait Take {\n\
           fn take[I: Iter[Item = fn() -> Unit does Clock]](self, items: I) -> Unit { () }\n\
         }\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let mut audit = compilation.audit.into_iter();
    let numbers = audit.find(|package| package.name == "numbers").unwrap();
    assert_eq!(numbers.effects, ["Clock", "Files"]);
}

// [PKG-12]
#[test]
fn audit_counts_the_functions_that_an_implementation_does_not_write_itself() {
    let base = "//! package: base\n\
                //! file: lib\n\
                import std/system/files (Files)\n\
                import std/time (Clock)\n\n\
                pub trait Run {\n\
                  fn run(self) -> Unit does Files\n\
                  fn later(self) -> Unit does Clock { () }\n\
                }\n\
                impl Run for i32 { fn run(self) -> Unit does Files { () } }\n";
    let effects_of = |numbers: &str| {
        let compilation = compile(&format!(
            "//! package: shop -> numbers, base\n\
             //! file: main\nfn main() -> Unit {{}}\n\
             //! package: numbers -> base\n\
             //! file: lib\n\
             import base (Run)\n\
             {numbers}{base}"
        ));
        assert_eq!(program::problems(&compilation), Vec::<String>::new());
        let mut audit = compilation.audit.into_iter();
        audit
            .find(|package| package.name == "numbers")
            .unwrap()
            .effects
    };
    // All functions come from the type inside.
    let derived = "\npub opaque type Id = i32 deriving (Run)\n";
    assert_eq!(effects_of(derived), ["Clock", "Files"]);
    // `later` has its code in the trait.
    let written = "import std/system/files (Files)\n\n\
                   pub type Work = { value: i32 }\n\
                   impl Run for Work { fn run(self) -> Unit does Files { () } }\n";
    assert_eq!(effects_of(written), ["Clock", "Files"]);
    // An argument that an alias does not use hides nothing.
    let phantom = "import std/system/files (Files)\n\n\
                   pub type Work = { value: i32 }\n\
                   type Secret = { x: i32 }\ntype Phantom[A] = Work\n\
                   impl Run for Phantom[Secret] { fn run(self) -> Unit does Files { () } }\n";
    assert_eq!(effects_of(phantom), ["Clock", "Files"]);
    let private = "import std/system/files (Files)\n\n\
                   type Work = { value: i32 }\n\
                   impl Run for Work { fn run(self) -> Unit does Files { () } }\n";
    assert_eq!(effects_of(private), Vec::<String>::new());
}

// [PKG-12]
#[test]
fn audit_looks_through_an_alias_from_another_package() {
    let compilation = compile(
        "//! package: shop -> numbers, base\n\
         //! file: main\nfn main() -> Unit {}\n\
         //! package: numbers -> base\n\
         //! file: lib\n\
         import base (Reader)\n\n\
         pub fn get() -> Reader { fn() -> String { \"\" } }\n\
         //! package: base\n\
         //! file: lib\n\
         import std/system/files (Files)\n\n\
         pub type Reader = fn() -> String does Files\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let numbers = compilation
        .audit
        .iter()
        .find(|package| package.name == "numbers")
        .unwrap();
    assert_eq!(numbers.effects, ["Files"]);
}

// [PKG-12]
#[test]
fn audit_includes_functions_of_public_implementations() {
    let compilation = compile(
        "//! package: shop -> numbers\n\
         //! file: main\nimport numbers\nfn main() -> Unit { numbers.work() }\n\
         //! package: numbers -> base\n\
         //! file: lib\n\
         import base (Run)\n\
         import std/system/files (Files)\n\
         import std/foreign (IO)\n\n\
         pub type Work = { value: i32 }\n\
         impl Run for Work {\n\
           fn run(self, work: fn() -> Unit does IO) -> Unit does Files { () }\n\
         }\n\
         pub fn work() -> Unit { () }\n\
         //! package: base\n\
         //! file: lib\n\
         import std/system/files (Files)\n\
         import std/foreign (IO)\n\n\
         pub trait Run {\n\
           fn run(self, work: fn() -> Unit does IO) -> Unit does Files\n\
         }\n",
    );
    assert_eq!(program::problems(&compilation), Vec::<String>::new());
    let numbers = compilation
        .audit
        .iter()
        .find(|package| package.name == "numbers")
        .unwrap();
    assert_eq!(numbers.effects, ["Files"]);
}
