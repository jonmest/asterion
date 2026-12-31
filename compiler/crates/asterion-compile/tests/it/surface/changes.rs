//! Which changes to a package other packages can see.

use std::fmt::Write as _;

use asterion_compile::{
    Dependency, Number, Origin, Package, PackageTarget, PackageTargets, Source, Surface, Used,
};

use crate::program;

/// The number that the change from `old` to `new` needs, and the reasons.
fn changes(old: &str, new: &str) -> (Number, Vec<String>) {
    let surface = |text| {
        let compilation = program::compile(&program::with_derived(text));
        let problems = program::problems(&compilation);
        compilation
            .surface
            .unwrap_or_else(|| panic!("{problems:?}"))
    };
    let changes = surface(new).changes_since(&surface(old));
    let number = asterion_compile::number(&changes);
    (
        number,
        changes.into_iter().map(|change| change.reason).collect(),
    )
}

/// Every change in a list needs the same number.
fn all_need(number: Number, changes_to_code: &[(&str, &str)]) {
    for (old, new) in changes_to_code {
        let (found, reasons) = changes(old, new);
        assert_eq!(found, number, "{old}\n{new}\n{reasons:?}");
    }
}

// [PKG-14]
#[test]
fn removing_or_changing_a_public_declaration_needs_the_first_number() {
    all_need(
        Number::First,
        &[
            ("pub fn f() -> i32 { 1 }", "fn f() -> i32 { 1 }"),
            ("pub fn f() -> i32 { 1 }", "pub(pkg) fn f() -> i32 { 1 }"),
            ("pub fn f() -> i32 { 1 }", "pub fn f() -> i64 { 1 }"),
            (
                "pub fn f(a: i32) -> i32 { a }",
                "pub fn f(b: i32) -> i32 { b }",
            ),
            (
                "pub fn f(a: i32) -> i32 { a }",
                "pub fn f(a: i32, b: i32) -> i32 { a + b }",
            ),
            (
                "pub fn f[T](a: T) -> T { a }",
                "pub fn f[T: Eq](a: T) -> T { a }",
            ),
            ("pub let limit: i32 = 1", "pub let limit: i64 = 1"),
            ("pub let limit = 1", "pub let limit = 1.0"),
            ("pub let limit = 1", "pub let limit: i64 = 1"),
            ("pub let limit: i32 = 1", "pub let limit = 1u8"),
            ("pub type A = { a: i32 }", "pub type A = { a: i64 }"),
            ("pub type A = | B | C", "pub type A = | B"),
            ("pub type A = | B(i32)", "pub type A = | B(i32, i32)"),
            (
                "pub type A = { a: i32 } deriving (Eq)",
                "pub type A = { a: i32 }",
            ),
            (
                "pub trait T { fn f(self) -> i32 }",
                "pub trait T { fn f(self) -> i64 }",
            ),
            (
                "pub trait T { fn f(self) -> i32 { 1 } }",
                "pub trait T { fn f(self) -> i32 }",
            ),
            (
                "pub type A = { a: i32 }\npub trait T { fn f(self) -> i32 }\n\
                 impl T for A { fn f(self) -> i32 { 1 } }",
                "pub type A = { a: i32 }\npub trait T { fn f(self) -> i32 }",
            ),
        ],
    );
}

// [PKG-14], [EXP-29]
#[test]
fn another_trait_for_the_values_of_a_tag_needs_the_first_number() {
    let with = |from: &str| {
        format!(
            "pub trait A {{ fn a(self) -> i32 }}\npub trait B {{ fn b(self) -> i32 }}\n\
             pub fn t(_text: Array[String], values: Array[i32]{from}) -> usize {{ values.len() }}"
        )
    };
    let (number, reasons) = changes(&with(" from A"), &with(" from B"));
    assert_eq!(number, Number::First);
    assert!(
        reasons[0].contains("values: Array[i32] from main.A"),
        "{reasons:?}"
    );
    assert_eq!(changes(&with(""), &with(" from A")).0, Number::First);
}

// [PKG-14], [TYP-67], [TYP-102], [TYP-103]
#[test]
fn another_form_outside_needs_the_first_number() {
    all_need(
        Number::First,
        &[
            (
                "pub type A = { a: i32 } deriving (Codec)",
                "pub type A = { a as \"b\": i32 } deriving (Codec)",
            ),
            (
                "pub type A = B | C deriving (Codec)",
                "pub type A = B | C deriving (Codec(names: \"snake_case\"))",
            ),
            (
                "pub type A = B { c_d: u8 } | E deriving (Encode(tag: \"a\"))",
                "pub type A = B { c_d: u8 } | E deriving (Encode(tag: \"a\", names: \"camelCase\"))",
            ),
            (
                "pub type A = B | C { d: String } deriving (Decode(tag: \"a\"))",
                "pub type A = B | C(String) as _ deriving (Decode(tag: \"a\"))",
            ),
            (
                "pub type A = B | C deriving (Codec(tag: \"a\"))",
                "pub type A = B | C deriving (Codec(tag: \"b\"))",
            ),
            (
                "pub type A = { b: u8 } deriving (Codec(unknown: Ignored))",
                "pub type A = { b: u8 } deriving (Codec)",
            ),
        ],
    );
}

// [PKG-14]
#[test]
fn a_change_to_the_effects_needs_the_first_number() {
    let effect = "pub effect Log { fn write(text: String) -> Unit }\n";
    all_need(
        Number::First,
        &[
            (
                &format!("{effect}pub fn f() -> Unit {{}}"),
                &format!("{effect}pub fn f() -> Unit does Log {{ Log.write(\"a\") }}"),
            ),
            (
                &format!("{effect}pub fn f() -> Unit does Log {{ Log.write(\"a\") }}"),
                &format!("{effect}pub fn f() -> Unit {{}}"),
            ),
            (
                "pub fn f(g: fn() -> i32) -> i32 { g() }",
                "pub fn f[E](g: fn() -> i32 does E) -> i32 does E { g() }",
            ),
        ],
    );
}

// [PKG-14]
#[test]
fn adding_to_what_others_have_to_handle_needs_the_first_number() {
    all_need(
        Number::First,
        &[
            ("pub type A = | B", "pub type A = | B | C"),
            ("pub type A = { a: i32 }", "pub type A = { a: i32, b: i32 }"),
            (
                "pub effect Log { fn write(text: String) -> Unit }",
                "pub effect Log { fn write(text: String) -> Unit\n fn end() -> Unit }",
            ),
            (
                "pub trait T { fn f(self) -> i32 }",
                "pub trait T { fn f(self) -> i32\n fn g(self) -> i32 }",
            ),
            (
                "pub fn f() -> i32 { 1 }",
                "import std/foreign (IO)\nextern \"js\" from \"./a.js\" { fn g() -> Unit does IO }\n\
                 pub fn f() -> i32 { 1 }",
            ),
        ],
    );
}

// [PKG-14]
#[test]
fn adding_a_public_declaration_needs_the_second_number() {
    all_need(
        Number::Second,
        &[
            (
                "pub fn f() -> i32 { 1 }",
                "pub fn f() -> i32 { 1 }\npub fn g() -> i32 { 2 }",
            ),
            ("fn f() -> i32 { 1 }", "pub fn f() -> i32 { 1 }"),
            (
                "pub fn f() -> i32 { 1 }",
                "pub fn f() -> i32 { 1 }\npub type A = { a: i32 }",
            ),
            (
                "pub trait T { fn f(self) -> i32 }",
                "pub trait T { fn f(self) -> i32\n fn g(self) -> i32 { 2 } }",
            ),
            (
                "pub type A = { a: i32 }",
                "pub type A = { a: i32 } deriving (Eq)",
            ),
            (
                "//! file: main\npub fn f() -> i32 { 1 }\n",
                "//! file: main\npub fn f() -> i32 { 1 }\n//! file: more\npub fn g() -> i32 { 2 }\n",
            ),
        ],
    );
}

// [PKG-14]
#[test]
fn everything_else_needs_the_third_number() {
    all_need(
        Number::Third,
        &[
            ("pub fn f() -> i32 { 1 }", "pub fn f() -> i32 { 2 }"),
            (
                "pub fn f() -> i32 { 1 }",
                "pub fn f() -> i32 { g() }\nfn g() -> i32 { 1 }",
            ),
            (
                "pub fn f() -> i32 { 1 }",
                "pub fn f() -> i32 { 1 }\npub(pkg) fn g() -> i32 { 1 }",
            ),
            (
                "pub fn f[T](a: T) -> T { a }",
                "pub fn f[Value](a: Value) -> Value { a }",
            ),
            ("pub opaque type Id = i32", "pub opaque type Id = i64"),
            (
                "pub opaque type Id = { a: i32 }",
                "pub opaque type Id = { a: i32, b: i32 }",
            ),
            (
                "pub effect A { fn a() -> Unit }\npub effect B { fn b() -> Unit }\n\
                 pub fn f() -> Unit does A, B { A.a()\n B.b() }",
                "pub effect A { fn a() -> Unit }\npub effect B { fn b() -> Unit }\n\
                 pub fn f() -> Unit does B, A { A.a()\n B.b() }",
            ),
            (
                "type Hidden = { a: i32 }\npub fn f() -> i32 { 1 }",
                "type Hidden = { a: i64 } deriving (Eq)\npub fn f() -> i32 { 1 }",
            ),
            (
                "//! file: main\nimport other (A)\npub fn f(a: A) -> A { a }\n//! file: other\npub type A = { a: i32 }\n",
                "//! file: main\nimport other\npub fn f(a: other.A) -> other.A { a }\n//! file: other\npub type A = { a: i32 }\n",
            ),
        ],
    );
}

// [PKG-14]
#[test]
fn a_new_trait_does_not_say_its_functions_now_need_an_implementation() {
    let (number, reasons) = changes(
        "pub fn f() -> i32 { 1 }",
        "pub fn f() -> i32 { 1 }\npub trait Show { fn show(self) -> String }",
    );
    assert_eq!(number, Number::Second, "{reasons:?}");
    assert!(
        !reasons
            .iter()
            .any(|reason| reason.contains("now needs an implementation")),
        "{reasons:?}"
    );
}

// [PKG-14]
#[test]
fn the_order_of_the_effects_of_an_implementation_does_not_matter() {
    let base = "pub effect Fail[A] { fn fail() -> Unit }\n\
                pub effect State[B] { fn state() -> Unit }\n\
                pub trait Show { fn show(self) -> String }\n";
    let one = "impl[A, B] Show for fn() -> Unit does (Fail[A], State[B]) {\n\
               fn show(self) -> String { \"\" }\n}\n";
    let other = "impl[A, B] Show for fn() -> Unit does (State[B], Fail[A]) {\n\
                 fn show(self) -> String { \"\" }\n}\n";
    let old = format!("{base}{one}");
    let new = format!("{base}{other}");
    let (number, reasons) = changes(&old, &new);
    assert_eq!(number, Number::Third, "{reasons:?}");
}

// [PKG-14]
#[test]
fn the_order_of_one_effect_with_other_arguments_does_not_matter() {
    let base = "pub effect Fail[A] { fn fail() -> Unit }\n\
                pub trait Show { fn show(self) -> String }\n";
    let one = "impl[A: Eq, B: Debug] Show for fn() -> Unit does (Fail[A], Fail[B]) {\n\
               fn show(self) -> String { \"\" }\n}\n";
    let other = "impl[A: Eq, B: Debug] Show for fn() -> Unit does (Fail[B], Fail[A]) {\n\
                 fn show(self) -> String { \"\" }\n}\n";
    let (number, reasons) = changes(&format!("{base}{one}"), &format!("{base}{other}"));
    assert_eq!(number, Number::Third, "{reasons:?}");
}

// [PKG-14]
#[test]
fn an_implementation_for_a_private_alias_of_a_public_type_is_public() {
    let with_impl = "type Hidden = i32\npub trait Run { fn run(self) -> i32 }\n\
                     impl Run for Hidden { fn run(self) -> i32 { 1 } }\n";
    let without = "type Hidden = i32\npub trait Run { fn run(self) -> i32 }\n";
    let (number, reasons) = changes(with_impl, without);
    assert_eq!(number, Number::First, "{reasons:?}");
}

// [PKG-14]
#[test]
fn an_alias_that_others_cannot_name_is_the_type_that_it_stands_for() {
    let base = "pub trait Run { fn run(self) -> i32 }\n";
    let same = |with_alias: &str, without: &str| {
        let (old, new) = (format!("{base}{with_alias}"), format!("{base}{without}"));
        assert_eq!(changes(&old, &new), (Number::Third, Vec::new()));
        assert_eq!(changes(&new, &old), (Number::Third, Vec::new()));
    };
    same(
        "type Hidden = i32\nimpl Run for Hidden { fn run(self) -> i32 { 1 } }\n",
        "impl Run for i32 { fn run(self) -> i32 { 1 } }\n",
    );
    // An argument that the alias does not use is not part of the type.
    same(
        "type Secret = { x: i32 }\ntype Phantom[A] = i32\n\
         impl Run for Phantom[Secret] { fn run(self) -> i32 { 1 } }\n",
        "impl Run for i32 { fn run(self) -> i32 { 1 } }\n",
    );
    // Also an alias that others can name, and one in what a type parameter needs.
    same(
        "type Secret = { x: i32 }\npub type Phantom[A] = i32\n\
         impl Run for Phantom[Secret] { fn run(self) -> i32 { 1 } }\n",
        "pub type Phantom[A] = i32\nimpl Run for i32 { fn run(self) -> i32 { 1 } }\n",
    );
    same(
        "type Hidden = i32\npub type Box[T] = { value: T }\n\
         impl[I: Iter[Item = Hidden]] Run for Box[I] { fn run(self) -> i32 { 1 } }\n",
        "pub type Box[T] = { value: T }\n\
         impl[I: Iter[Item = i32]] Run for Box[I] { fn run(self) -> i32 { 1 } }\n",
    );
    // A row has no order, also when one effect is there twice.
    let twice = |row: &str, chosen: &str| {
        format!(
            "pub trait Pick {{ type Out }}\n\
             impl[A, B] Pick for fn() -> Unit does ({row}) {{ type Out = {chosen} }}\n\
             impl Run for i32 {{ fn run(self) -> i32 {{ 1 }} }}\n"
        )
    };
    same(
        &twice("Fail[A], Fail[B]", "A"),
        &twice("Fail[B], Fail[A]", "A"),
    );
    same(
        &twice("Fail[A], Fail[B]", "A"),
        &twice("Fail[A], Fail[B]", "B"),
    );
    // The type parameters are counted in the type itself.
    same(
        "type Flip[A, B] = (B, A)\n\
         impl[X: Eq, Y: Debug] Run for Flip[X, Y] { fn run(self) -> i32 { 1 } }\n",
        "impl[X: Eq, Y: Debug] Run for (Y, X) { fn run(self) -> i32 { 1 } }\n",
    );
}

// [EFF-37], [PKG-14]
#[test]
fn a_public_name_for_several_effects_is_compared_by_its_effects() {
    let base = "pub effect Log { fn write(text: String) -> Unit }\n\
                pub effect Tick { fn now() -> i32 }\n";
    let with = |rest: &str| format!("{base}{rest}");
    let named = with("pub effect App = Log, Tick\npub fn run() -> i32 does App { Tick.now() }\n");
    // A function says the same with the name and with its effects, in any order.
    let plain =
        with("pub effect App = Tick, Log\npub fn run() -> i32 does Tick, Log { Tick.now() }\n");
    assert_eq!(changes(&named, &plain), (Number::Third, Vec::new()));
    // Another effect in the name changes every function that uses it.
    let fewer = with("pub effect App = Tick\npub fn run() -> i32 does App { Tick.now() }\n");
    let (number, reasons) = changes(&named, &fewer);
    assert_eq!(number, Number::First);
    assert_eq!(reasons.len(), 2, "{reasons:?}");
    let gone = with("pub fn run() -> i32 does Log, Tick { Tick.now() }\n");
    assert_eq!(changes(&named, &gone).0, Number::First);
    assert_eq!(changes(&gone, &named).0, Number::Second);
}

// [TYP-67], [PKG-14]
#[test]
fn the_names_for_the_outside_belong_to_each_trait() {
    let plain = "pub type A = { b_c: u8 } deriving (Codec)";
    let styled = "pub type A = { b_c: u8 } deriving (Codec(names: \"camelCase\"))";
    let (number, reasons) = changes(plain, styled);
    assert_eq!(number, Number::First);
    assert_eq!(
        reasons,
        [
            "`impl @std/encoding.Decode for main.A` changed\n    before: impl {  }\n    now:    \
             impl { b_c as \"bC\" }",
            "`impl @std/encoding.Encode for main.A` changed\n    before: impl {  }\n    now:    \
             impl { b_c as \"bC\" }",
        ]
    );
    // What is outside is the same.
    let own = "pub type A = { b_c as \"bC\": u8 } deriving (Codec)";
    assert_eq!(changes(styled, own), (Number::Third, Vec::new()));
    // Another trait with other names is new, and changes none of those that were there.
    let more = "pub type A = { b_c: u8 } deriving (Codec, FromRow(names: \"camelCase\"))";
    assert_eq!(changes(plain, more).0, Number::Second);
    let variants = |style: &str| {
        let settings = format!("tag: \"type\", names: \"{style}\"");
        format!("pub type A = B {{ c_d: u8 }} | EF deriving (Encode({settings}))")
    };
    let (_, reasons) = changes(&variants("snake_case"), &variants("kebab-case"));
    assert_eq!(
        reasons,
        [
            "`impl @std/encoding.Encode for main.A` changed\n    before: impl { tag \"type\"; B as \
             \"b\"; EF as \"ef\" }\n    now:    impl { tag \"type\"; B as \"b\"; B.c_d as \"c-d\"; EF \
             as \"ef\" }"
        ]
    );
}

// [TYP-101], [PKG-14]
#[test]
fn a_public_name_for_several_traits_is_compared_by_its_traits() {
    let base = "pub trait Show { fn show(self) -> i32 }\npub trait Hide { fn hide(self) -> i32 }\n";
    let with = |rest: &str| format!("{base}{rest}");
    let named = with("pub trait Both = Show + Hide\npub fn f[T: Both](a: T) -> i32 { a.show() }\n");
    // A function says the same with the name and with its traits, in any order.
    let plain =
        with("pub trait Both = Hide + Show\npub fn f[T: Hide + Show](a: T) -> i32 { a.show() }\n");
    assert_eq!(changes(&named, &plain), (Number::Third, Vec::new()));
    // Another trait in the name changes everything that uses it.
    let more =
        with("pub trait Both = Show + Hide + Eq\npub fn f[T: Both](a: T) -> i32 { a.show() }\n");
    let (number, reasons) = changes(&named, &more);
    assert_eq!(number, Number::First);
    assert_eq!(reasons.len(), 2, "{reasons:?}");
    let gone = with("pub fn f[T: Show + Hide](a: T) -> i32 { a.show() }\n");
    assert_eq!(changes(&named, &gone).0, Number::First);
    assert_eq!(changes(&gone, &named).0, Number::Second);
    // The same for what a type derives, and what a trait requires.
    let derived = |traits: &str| format!("pub type A = {{ b: u8 }} deriving ({traits})");
    let same = changes(&derived("Codec"), &derived("Encode, Decode"));
    assert_eq!(same, (Number::Third, Vec::new()));
    let own = "pub trait Page: Show + Hide { fn path(self) -> i32 }\n";
    let short = "pub trait Page: Both { fn path(self) -> i32 }\ntrait Both = Show + Hide\n";
    let same = changes(&with(own), &with(&short.replace("\ntrait", "\npub trait")));
    assert_eq!(same.0, Number::Second);
}

// [PKG-14]
#[test]
fn giving_a_trait_function_a_default_body_breaks_nobody() {
    let required = "pub trait Show { fn show(self) -> String }";
    let default = "pub trait Show { fn show(self) -> String { \"\" } }";
    assert_eq!(changes(required, default), (Number::Third, Vec::new()));
    let (number, _) = changes(default, required);
    assert_eq!(number, Number::First);
}

// [PKG-14]
#[test]
fn an_implementation_that_contains_a_private_type_is_not_public() {
    let trait_only = "pub trait Show { fn show(self) -> String }\ntype Hidden = { a: i32 }\n";
    let list = format!(
        "{trait_only}impl Show for Array[Hidden] {{ fn show(self) -> String {{ \"\" }} }}\n"
    );
    let tuple = format!(
        "{trait_only}impl Show for (Hidden, i32) {{ fn show(self) -> String {{ \"\" }} }}\n"
    );
    for implementation in [list, tuple] {
        let (number, reasons) = changes(trait_only, &implementation);
        assert_eq!(number, Number::Third, "{reasons:?}");
        let (number, reasons) = changes(&implementation, trait_only);
        assert_eq!(number, Number::Third, "{reasons:?}");
    }
}

// [PKG-14]
#[test]
fn the_order_of_the_type_parameters_of_an_implementation_does_not_matter() {
    let base = "pub trait Show { fn show(self) -> String }\n\
                pub type Pair[A, B] = { a: A, b: B }\n";
    let plain = [
        "impl[A, B] Show for Pair[A, B] { fn show(self) -> String { \"\" } }",
        "impl[B, A] Show for Pair[A, B] { fn show(self) -> String { \"\" } }",
    ];
    let bounded = [
        "impl[A: Eq, B: Eq] Show for Pair[A, B] { fn show(self) -> String { \"\" } }",
        "impl[B: Eq, A: Eq] Show for Pair[A, B] { fn show(self) -> String { \"\" } }",
    ];
    for [one, other] in [plain, bounded] {
        let old = format!("{base}{one}\n");
        let new = format!("{base}{other}\n");
        let (number, reasons) = changes(&old, &new);
        assert_eq!(number, Number::Third, "{reasons:?}");
    }
}

// [PKG-14]
#[test]
fn system_effects_inside_the_types_of_public_declarations_are_noticed() {
    let old = "pub fn f() -> i32 { 1 }";
    let cases = [
        (
            "Files",
            "import std/system/files (Files)\n\npub fn f() -> i32 { 1 }\n\
             pub fn g() -> fn() -> String does Files { fn() -> String does Files { \"\" } }",
        ),
        (
            "IO",
            "import std/foreign (IO)\n\npub fn f() -> i32 { 1 }\n\
             pub fn g(run: fn(fn() -> Unit does IO) -> Unit) -> Unit { () }",
        ),
        (
            "Files",
            "import std/system/files (Files)\n\npub fn f() -> i32 { 1 }\n\
             pub let g: fn() -> String does Files = fn() -> String does Files { \"\" }",
        ),
        (
            "IO",
            "import std/foreign (IO)\n\npub fn f() -> i32 { 1 }\n\
             pub trait Run { fn run(self) -> fn() -> Unit does IO }\n\
             pub type A = { a: i32 }\n\
             impl Run for A {\n\
               fn run(self) -> fn() -> Unit does IO { fn() () }\n\
             }",
        ),
    ];
    for (effect, new) in cases {
        let (_, reasons) = changes(old, new);
        let expected = format!("the public functions use `{effect}` for the first time");
        assert!(reasons.contains(&expected), "{reasons:?}");
    }
}

// [PKG-14]
#[test]
fn a_type_of_a_dependency_and_a_type_of_an_own_module_are_different() {
    let own = program::compile(
        "//! file: main\nimport util (T)\npub fn f() -> T { T { a: 1 } }\n\
         //! file: util\npub type T = { a: i32 }\n",
    );
    let own = own
        .surface
        .unwrap_or_else(|| panic!("own module did not compile"));
    let source = |module: &str, text: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    let shop = Package {
        excerpts: Vec::new(),
        name: Some("shop".to_owned()),
        line: None,
        dependencies: vec![Dependency {
            name: "util".to_owned(),
            package: 1,
            used: Used::Everywhere,
        }],
        layers: Vec::new(),
        targets: PackageTargets::default(),
        offers: Vec::new(),
        is_fetched: false,
        sources: vec![source(
            "main",
            "import util (T)\npub fn f() -> T { T { a: 1 } }\n",
        )],
    };
    let util = Package {
        excerpts: Vec::new(),
        name: Some("util".to_owned()),
        line: None,
        dependencies: Vec::new(),
        layers: Vec::new(),
        targets: PackageTargets::default(),
        offers: Vec::new(),
        is_fetched: false,
        sources: vec![source("lib", "pub type T = { a: i32 }\n")],
    };
    let compilation = program::compile_packages(vec![shop, util]);
    let problems = program::problems(&compilation);
    let dependency = compilation
        .surface
        .unwrap_or_else(|| panic!("{problems:?}"));
    let changes = dependency.changes_since(&own);
    assert_eq!(asterion_compile::number(&changes), Number::First);
    let reasons: Vec<_> = changes.into_iter().map(|change| change.reason).collect();
    assert!(
        reasons
            .iter()
            .any(|reason| reason.starts_with("`main.f` changed")),
        "{reasons:?}"
    );
}

// [PKG-14]
#[test]
fn a_type_with_the_same_name_from_another_module_is_a_change() {
    let old = "//! file: main\nimport a (Id)\npub fn f(id: Id) -> Id { id }\n\
               //! file: a\npub type Id = { a: i32 }\n//! file: b\npub type Id = { a: i32 }\n";
    let new = old.replace("import a (Id)", "import b (Id)");
    let (number, reasons) = changes(old, &new);
    assert_eq!(number, Number::First);
    assert_eq!(
        reasons,
        ["`main.f` changed\n    before: fn(id: a.Id) -> a.Id\n    now:    fn(id: b.Id) -> b.Id"]
    );
}

// [PKG-14]
#[test]
fn the_reasons_name_what_changed() {
    let (number, reasons) = changes(
        "pub fn f() -> i32 { 1 }\npub fn g() -> i32 { 1 }",
        "pub fn g() -> i32 { 1 }\npub fn h() -> i32 { 1 }",
    );
    assert_eq!(number, Number::First);
    assert_eq!(reasons, ["`main.f` is gone", "`main.h` is new"]);
}

// [PKG-17]
#[test]
fn using_a_system_effect_for_the_first_time_is_listed() {
    let old = "pub fn f() -> i32 { 1 }";
    let new = "pub fn f() -> i32 { 1 }\n\
               pub fn show() -> Unit does Console { print_line(\"a\") }";
    let (number, reasons) = changes(old, new);
    assert_eq!(number, Number::Second);
    assert_eq!(
        reasons,
        [
            "the public functions use `Console` for the first time",
            "`main.show` is new"
        ]
    );
    // A private function shows nothing.
    let hidden = "pub fn f() -> i32 { 1 }\n\
                  fn show() -> Unit does Console { print_line(\"a\") }";
    assert_eq!(changes(old, hidden), (Number::Third, Vec::new()));
}

/// What a package `shop` shows that uses the package `money` with these compatible versions.
fn with_dependency(code: &str, line: &str) -> Surface {
    let source = |module: &str, text: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: text.to_owned(),
        origin: Origin::Source,
    };
    let shop = Package {
        excerpts: Vec::new(),
        name: Some("shop".to_owned()),
        line: None,
        dependencies: vec![Dependency {
            name: "money".to_owned(),
            package: 1,
            used: Used::Everywhere,
        }],
        layers: Vec::new(),
        targets: PackageTargets::default(),
        offers: Vec::new(),
        is_fetched: false,
        sources: vec![source("lib", code)],
    };
    let money = Package {
        excerpts: Vec::new(),
        name: Some("money".to_owned()),
        line: Some(line.to_owned()),
        dependencies: Vec::new(),
        layers: Vec::new(),
        targets: PackageTargets::default(),
        offers: Vec::new(),
        is_fetched: false,
        sources: vec![source("lib", "pub type Money = { cents: i32 }\n")],
    };
    let compilation = program::compile_packages(vec![shop, money]);
    let problems = program::problems(&compilation);
    compilation
        .surface
        .unwrap_or_else(|| panic!("{problems:?}"))
}

// [PKG-14]
#[test]
fn a_dependency_in_public_declarations_cannot_move_to_an_incompatible_version() {
    let public = "import money (Money)\n\npub fn price() -> Money { Money { cents: 1 } }\n";
    let changes = with_dependency(public, "2.x").changes_since(&with_dependency(public, "1.x"));
    assert_eq!(asterion_compile::number(&changes), Number::First);
    let reasons: Vec<_> = changes.into_iter().map(|change| change.reason).collect();
    assert_eq!(
        reasons,
        ["`money`, whose declarations are part of the public ones, moved from 1.x to 2.x"]
    );
    // Other packages do not see a dependency that is only used inside.
    let inside = "import money (Money)\n\npub fn price() -> i32 { Money { cents: 1 }.cents }\n";
    let changes = with_dependency(inside, "2.x").changes_since(&with_dependency(inside, "1.x"));
    assert_eq!(changes, []);
}

// [PKG-14]
#[test]
fn a_dependency_in_an_effect_row_of_a_public_function_type_is_public() {
    let public = "import money (Money)\n\n\
                  pub fn run(work: fn() -> Unit does Fail[Money]) -> Unit { () }\n";
    let changes = with_dependency(public, "2.x").changes_since(&with_dependency(public, "1.x"));
    assert_eq!(asterion_compile::number(&changes), Number::First);
    let reasons: Vec<_> = changes.into_iter().map(|change| change.reason).collect();
    assert_eq!(
        reasons,
        ["`money`, whose declarations are part of the public ones, moved from 1.x to 2.x"]
    );
}

// [PKG-14]
#[test]
fn a_dependency_named_only_by_a_private_function_is_not_public() {
    let private = "import money (Money)\n\nfn price() -> Money { Money { cents: 1 } }\n";
    let changes = with_dependency(private, "2.x").changes_since(&with_dependency(private, "1.x"));
    assert_eq!(changes, []);
}

// [PKG-14]
#[test]
fn a_dependency_behind_a_private_alias_of_an_implementation_is_public() {
    let code = "import money (Money)\n\ntype Hidden = Money\n\
                pub trait Run { fn run(self) -> i32 }\n\
                impl Run for Hidden { fn run(self) -> i32 { 1 } }\n";
    let changes = with_dependency(code, "2.x").changes_since(&with_dependency(code, "1.x"));
    let reasons: Vec<_> = changes.into_iter().map(|change| change.reason).collect();
    assert_eq!(
        reasons,
        ["`money`, whose declarations are part of the public ones, moved from 1.x to 2.x"]
    );
}

// [PKG-14], [ARC-20]
#[test]
fn an_alias_that_stands_for_a_large_type_is_compared_with_its_name() {
    // The type has 2 to the power of 15 parts, which is allowed, but too many to write out.
    let mut code = "pub trait Run { fn run(self) -> i32 }\ntype D0[T] = (T, T)\n".to_owned();
    for depth in 1..=13 {
        writeln!(code, "type D{depth}[T] = D{}[(T, T)]", depth - 1).unwrap();
    }
    let with = format!("{code}impl Run for D13[i32] {{ fn run(self) -> i32 {{ 1 }} }}\n");
    assert_eq!(changes(&with, &with), (Number::Third, Vec::new()));
    assert_eq!(changes(&with, &code).0, Number::First);
}

const NOTES: &str = "pub type Note = { title: String } deriving (Eq, Debug, Codec)\n\
                     pub effect Notes {\n  fn add(note: Note) -> i32\n  fn count() -> i32\n} \
                     deriving (Remote)\n";

// [PKG-14], [PRG-20]
#[test]
fn a_change_of_an_effect_with_deriving_remote_is_one_change() {
    let added = NOTES.replace("  fn count", "  fn remove(id: i32) -> Unit\n  fn count");
    let removed = NOTES.replace("  fn count() -> i32\n", "");
    let changed = NOTES.replace("add(note: Note)", "add(note: Note, at: i32)");
    for new in [added, removed, changed] {
        let (number, reasons) = changes(NOTES, &new);
        assert_eq!(number, Number::First, "{new}");
        assert_eq!(reasons.len(), 1, "{new}\n{reasons:?}");
        assert!(
            reasons[0].starts_with("`main.Notes` changed"),
            "{reasons:?}"
        );
    }
    let plain = NOTES.replace(" deriving (Remote)", "");
    let (number, reasons) = changes(&plain, NOTES);
    assert_eq!(number, Number::Second, "{reasons:?}");
    let (number, reasons) = changes(NOTES, &plain);
    assert_eq!(number, Number::First, "{reasons:?}");
    assert!(
        reasons.iter().all(|reason| reason.ends_with("is gone")),
        "{reasons:?}"
    );
}

// [PKG-14], [EXP-08]
#[test]
fn default_values_are_part_of_a_function() {
    let with_one = "pub fn f(a: i32, b: i32 = 1, run: fn() -> i32) -> i32 { a + b + run() }";
    all_need(
        Number::Second,
        &[(
            with_one,
            "pub fn f(a: i32, b: i32 = 1, c: Bool = false, run: fn() -> i32) -> i32 { a + b + run() }",
        )],
    );
    all_need(
        Number::First,
        &[
            // Another default: a call that leaves it out means something else.
            (
                with_one,
                "pub fn f(a: i32, b: i32 = 2, run: fn() -> i32) -> i32 { a + b + run() }",
            ),
            // A new default last: a block after a call would go to it.
            (
                with_one,
                "pub fn f(a: i32, b: i32 = 1, run: fn() -> i32, c: i32 = 0) -> i32 { a + b + c }",
            ),
            // A new default first: an argument without a name would go to it.
            (
                "pub fn f(a: i32 = 1, run: fn() -> i32) -> i32 { a + run() }",
                "pub fn f(b: i32 = 0, a: i32 = 1, run: fn() -> i32) -> i32 { a + b + run() }",
            ),
            // The first default: the function could be used as a value before.
            (
                "pub fn f(a: i32) -> i32 { a }",
                "pub fn f(a: i32, b: i32 = 1) -> i32 { a + b }",
            ),
            // A default taken away, or given to a parameter that had none.
            (
                with_one,
                "pub fn f(a: i32, b: i32, run: fn() -> i32) -> i32 { a + b + run() }",
            ),
            (
                with_one,
                "pub fn f(a: i32 = 0, b: i32 = 1, run: fn() -> i32) -> i32 { a + b + run() }",
            ),
            // A new parameter with a default, and a change of the result.
            (
                with_one,
                "pub fn f(a: i32, b: i32 = 1, c: i32 = 0, run: fn() -> i32) -> i64 { 1 }",
            ),
        ],
    );
}

/// What a package shows that is for these targets, with the module `page` in `browser_modules` or
/// not.
fn with_targets(targets: &[PackageTarget], browser_modules: &[&str]) -> Surface {
    let source = |module: &str| Source {
        path: format!("{module}.ast"),
        module: module.to_owned(),
        text: "pub fn one() -> i32 { 1 }\n".to_owned(),
        origin: Origin::Source,
    };
    let package = Package {
        name: Some("shop".to_owned()),
        targets: PackageTargets {
            targets: targets.to_vec(),
            browser_modules: browser_modules.iter().map(ToString::to_string).collect(),
        },
        sources: vec![source("lib"), source("page")],
        ..Package::default()
    };
    program::compile_packages(vec![package]).surface.unwrap()
}

// [PKG-03], [PKG-14]
#[test]
fn taking_away_a_target_needs_a_new_first_number() {
    let both = with_targets(&PackageTarget::ALL, &[]);
    let part = with_targets(&PackageTarget::ALL, &["page"]);
    let native = with_targets(&[PackageTarget::Native], &[]);
    let reasons = |changes: Vec<asterion_compile::Change>| {
        assert!(changes.iter().all(|change| change.number == Number::First));
        let reasons = changes.into_iter().map(|change| change.reason);
        reasons.collect::<Vec<_>>()
    };
    assert_eq!(
        reasons(native.changes_since(&both)),
        [
            "`lib` no longer works for `browser`",
            "`page` no longer works for `browser`"
        ]
    );
    assert_eq!(
        reasons(part.changes_since(&both)),
        ["`page` no longer works for `native`"]
    );
    assert_eq!(both.changes_since(&native), []);
}

// [MOD-34], [PKG-14]
#[test]
fn a_declaration_behind_an_index_is_one_of_the_index() {
    let one = "//! file: yaml\npub type Json = | Null\npub fn parse() -> Json { Null }\n";
    let split = "//! file: yaml\npub import yaml/parser (parse)\npub import yaml/json (Json)\n\
                 //! file: yaml/json\npub(pkg) type Json = | Null\n\
                 //! file: yaml/parser\nimport yaml/json (Json)\n\
                 pub(pkg) fn parse() -> Json { Null }\npub(pkg) fn inside() -> Json { Null }\n";
    assert_eq!(changes(one, split), (Number::Third, Vec::new()));
    assert_eq!(changes(split, one), (Number::Third, Vec::new()));
    let without = split.replace("pub import yaml/parser (parse)\n", "");
    let (number, reasons) = changes(split, &without);
    assert_eq!(number, Number::First);
    assert_eq!(reasons, ["`yaml.parse` is gone"]);
    let more = split.replace("(parse)\n", "(parse, inside)\n");
    let (number, reasons) = changes(split, &more);
    assert_eq!(number, Number::Second);
    assert_eq!(reasons, ["`yaml.inside` is new"]);
}

// [MOD-45], [PKG-14]
#[test]
fn a_function_that_comes_with_a_type_is_one_of_the_type() {
    let one = "//! file: calendar\npub import calendar/day (Day)\npub import calendar/hour (Hour)\n\
               //! file: calendar/day\npub(pkg) type Day = { number: i32 }\n\
               pub fn next(day: Day) -> Day { Day { number: day.number + 1 } }\n\
               pub fn parse(number: i32) -> Option[Day] { Some(Day { number }) }\n\
               //! file: calendar/hour\npub(pkg) type Hour = { of: i32 }\n\
               pub fn parse(of: i32) -> Option[Hour] { Some(Hour { of }) }\n";
    // Which file of the package has the type is nothing that others know.
    let moved = one.replace("calendar/day", "calendar/days");
    assert_eq!(changes(one, &moved), (Number::Third, Vec::new()));
    let without = one.replace("pub fn next", "pub(pkg) fn next");
    let (number, reasons) = changes(one, &without);
    assert_eq!(number, Number::First);
    assert_eq!(reasons, ["`calendar.Day.next` is gone"]);
    // Now it is one that others can also import.
    let named = without.replace("(Day)", "(Day, next)");
    let (_, reasons) = changes(&without, &named);
    assert_eq!(reasons, ["`calendar.next` is new"]);
}
