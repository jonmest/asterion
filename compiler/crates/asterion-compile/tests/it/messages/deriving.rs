//! What the messages say about how derived traits write names (TYP-67), and about names for several
//! traits (TYP-101).

use crate::program;

/// Compares all problems of each program, without the rule and the place of an error.
fn compare(rule: &str, cases: &[(&str, &[&str])]) {
    for (code, wanted) in cases {
        let found = program::problems(&program::compile(&program::with_derived(code)));
        let start = format!(" error[{rule}] ");
        let found = found.iter().map(|problem| {
            let said = problem.split_once(&start).map(|(_, message)| message);
            said.unwrap_or(problem)
        });
        assert_eq!(found.collect::<Vec<_>>(), *wanted, "{code}");
    }
}

// [TYP-67]
#[test]
fn the_form_that_the_language_had_before_is_shown_as_it_is_now() {
    let shown = |clause: &str| {
        format!(
            "a type cannot have `as`, only its fields and variants; to change how all their names \
             are written in JSON and elsewhere, write `deriving ({clause})`"
        )
    };
    for (code, clause) in [
        (
            "type A as \"camelCase\" = { b_c: u8 } deriving (Eq, FromRow, Codec)",
            "Eq, FromRow(names: \"camelCase\"), Codec(names: \"camelCase\")",
        ),
        (
            "opaque type A as \"snake_case\" = | B deriving (Encode, Decode(a))\n\
             fn a(b: A) -> A does Fail[String] { b }",
            "Encode(names: \"snake_case\"), Decode(a, names: \"snake_case\")",
        ),
        (
            "import std/encoding (Codec)\ntrait Kept = Codec + Eq\ntype A as \"UPPER_CASE\" = B | C deriving (Debug, Kept)",
            "Debug, Kept(names: \"UPPER_CASE\")",
        ),
        // Nothing uses the names yet, and the text is no way to write them.
        (
            "type A as \"aB\" = { b: u8 } deriving (Eq)",
            "Eq, Codec(names: \"camelCase\")",
        ),
        // Also at another wrong place.
        (
            "type A = { b: u8 } as \"kebab-case\" deriving (Codec)",
            "Codec(names: \"kebab-case\")",
        ),
    ] {
        compare("TYP-67", &[(code, &[&shown(clause)])]);
    }
    let without_names = "a type cannot have `as`, only its fields and variants";
    compare(
        "TYP-67",
        &[("type A as \"camelCase\" = u8", &[without_names])],
    );
}

// [TYP-67]
#[test]
fn only_a_trait_that_uses_names_has_a_way_to_write_them() {
    let unused = |name: &str| {
        format!(
            "`names` has no effect on `{name}`; write it at a trait that reads or writes values, \
             as in `Codec(names: \"camelCase\")`"
        )
    };
    for name in ["Eq", "Ord", "Debug", "Arbitrary"] {
        let eq = if name == "Ord" { "Eq, " } else { "" };
        let code = format!("type A = {{ b: u8 }} deriving ({eq}{name}(names: \"camelCase\"))");
        compare("TYP-67", &[(&code, &[&unused(name)])]);
    }
    compare(
        "TYP-67",
        &[
            (
                "trait Kept = Eq + Debug\ntype A = { b: u8 } deriving (Kept(names: \"camelCase\"))",
                &[&unused("Kept")],
            ),
            (
                "type A = B | C deriving (FromColumn, FromRow(names: \"camelCase\"))",
                &[
                    "`FromRow` reads this type from one column with `FromColumn`, so write `names` \
                     at `FromColumn`",
                ],
            ),
        ],
    );
    // Every trait that uses them.
    for traits in [
        "Encode(names: \"camelCase\")",
        "Decode(names: \"PascalCase\")",
        "Codec(names: \"snake_case\")",
        "FromRow(names: \"kebab-case\"), ToRow(names: \"kebab-case\")",
        "Arguments(names: \"UPPER_CASE\")",
    ] {
        compare(
            "TYP-67",
            &[(&format!("type A = {{ b: u8 }} deriving ({traits})"), &[])],
        );
    }
    let column = "type A = B | C deriving (ToSql(names: \"camelCase\"), FromColumn(names: \
                  \"camelCase\"), Arguments(names: \"snake_case\"), FromRow)";
    compare("TYP-67", &[(column, &[])]);
}

// [TYP-67]
#[test]
fn two_traits_that_belong_together_write_names_in_the_same_way() {
    let said = |traits: [&str; 2], clause: &str| {
        let [first, second] = traits;
        format!(
            "`{first}` and `{second}` of a type need the same `names`, or it could not read what it \
             wrote; write `{clause}`"
        )
    };
    let json = ["Encode", "Decode"];
    for (code, message) in [
        (
            "type A = { b: u8 } deriving (Encode(names: \"camelCase\"), Decode)",
            said(json, "Codec(names: \"camelCase\")"),
        ),
        (
            "type A = { b: u8 } deriving (Decode(names: \"camelCase\"), Encode(names: \"snake_case\"))",
            said(json, "Codec(names: \"camelCase\")"),
        ),
        (
            "opaque type A = { b: u8 } deriving (Encode, Decode(a, names: \"camelCase\"))\n\
             fn a(b: A) -> A does Fail[String] { b }",
            said(json, "Codec(a, names: \"camelCase\")"),
        ),
        (
            "type A = { b: u8 } deriving (ToRow, FromRow(names: \"camelCase\"))",
            said(
                ["ToRow", "FromRow"],
                "ToRow(names: \"camelCase\"), FromRow(names: \"camelCase\")",
            ),
        ),
        (
            "type A = B | C deriving (ToSql(names: \"snake_case\"), FromColumn)",
            said(
                ["ToSql", "FromColumn"],
                "ToSql(names: \"snake_case\"), FromColumn(names: \"snake_case\")",
            ),
        ),
    ] {
        compare("TYP-67", &[(code, &[&message])]);
    }
    // One of them alone, and two that do not belong together.
    compare(
        "TYP-67",
        &[(
            "type A = { b: u8 } deriving (FromRow, Encode(names: \"camelCase\"))",
            &[],
        )],
    );
}

// [TYP-67]
#[test]
fn two_names_are_the_same_only_for_a_trait_that_writes_both_so() {
    let same = "two fields have the name `bC` in JSON and elsewhere";
    let fields = "{ b_c: u8, d as \"bC\": u8 }";
    let with = |traits: &str| format!("type A = {fields} deriving ({traits})");
    compare(
        "TYP-67",
        &[
            (&with("Codec"), &[]),
            (&with("Codec, FromRow(names: \"camelCase\")"), &[same]),
            (
                &with("Codec(names: \"camelCase\"), FromRow(names: \"camelCase\")"),
                &[same],
            ),
            (
                "type A = B { c_d: u8, cD: u8 } | E deriving (Encode(tag: \"a\", names: \"camelCase\"))",
                &["two fields have the name `cD` in JSON and elsewhere"],
            ),
        ],
    );
}

// [TYP-101]
#[test]
fn a_name_for_several_traits_stands_for_others() {
    let itself = |name: &str| {
        format!("`{name}` is declared with itself: write the names of other traits after the `=`")
    };
    compare(
        "TYP-101",
        &[
            ("trait A = Eq + A", &[&itself("A")]),
            (
                "trait A = Eq + B\ntrait B = Ord + C\ntrait C = Debug + A\ntrait D = A + Eq",
                &[&itself("A"), &itself("B"), &itself("C")],
            ),
            // What does not mean anything gives no other message where it is used.
            (
                "trait A = Eq + A\nfn f[T: A](a: T) -> T { a }\nfn g() -> i32 { f(1) }",
                &[&itself("A")],
            ),
            ("trait A = Eq + B\ntrait B = Ord + Debug", &[]),
        ],
    );
    compare(
        "MOD-12",
        &[(
            "trait A { fn b(self) -> u8 }\npub trait C = A + Eq",
            &["everyone can use this declaration, but not the `A` in it"],
        )],
    );
    compare(
        "TYP-33",
        &[(
            "import std/encoding (Codec)\nfn f(_a: Codec) -> u8 { 1 }",
            &[
                "this is a trait and not a type; write a type parameter that has the trait, as in \
                 `fn show[T: Display](value: T)`",
            ],
        )],
    );
}

// [TYP-101]
#[test]
fn a_name_for_several_traits_has_nothing_of_its_own() {
    let codec = "import std/encoding (Codec, Value)\n";
    let with = |rest: &str| format!("{codec}{rest}");
    compare(
        "TYP-101",
        &[
            (
                &with("fn f(a: Value) -> Value { Codec.encode(a) }"),
                &[
                    "`Codec` is a name for several traits, and has no functions of its own: write \
                   `Encode.encode`",
                ],
            ),
            (
                &with("fn f(a: Value) -> Value { Codec.write(a) }"),
                &[
                    "`Codec` is a name for several traits, and has no functions of its own: write \
                   `Encode.write`",
                ],
            ),
            (
                &with("fn f[T: Codec[Item = u8]](a: T) -> Value { a.encode() }"),
                &[
                    "`Codec` is a name for several traits and has no `Item`; write `Item = ...` at \
                     the trait that has it, as in `Codec + Iter[Item = i32]`",
                ],
            ),
            (
                &with("type A = { b: Value }\nimpl Codec for A {}"),
                &[
                    "`Codec` is a name for several traits, and a type implements each of them: write \
                   `impl Encode for A` and `impl Decode for A`",
                ],
            ),
        ],
    );
    // A function of one of its traits needs no other import.
    let method = "import std/encoding (Codec)\n\
                  fn f[T: Codec](a: T) -> String { a.encode().debug() }\n\
                  fn g() -> String { f(1) }";
    compare("TYP-101", &[(method, &[])]);
    let only_method = "import std/encoding (Codec)\nfn f() -> String { 1.encode().debug() }";
    compare("TYP-101", &[(only_method, &[])]);
}

// [TYP-101], [TYP-24]
#[test]
fn what_is_after_a_name_for_several_traits_goes_to_those_that_can_use_it() {
    compare(
        "TYP-101",
        &[(
            "import std/encoding (Encode)\ntrait Kept = Eq + Encode\n\
             type A = { b: u8 } deriving (Kept(check))\nfn check(a: A) -> A { a }",
            &[
                "`Kept` cannot have a function in parentheses; only `Decode` and `FromColumn` have \
                 one, as in `Decode(parse)`",
            ],
        )],
    );
    compare(
        "TYP-24",
        &[(
            "trait Show { fn show(self) -> u8 }\ntrait Kept = Eq + Show\n\
             type A = { b: u8 } deriving (Kept)",
            &["`Show`, one of the traits that `Kept` stands for, cannot be derived"],
        )],
    );
    compare(
        "TYP-22",
        &[(
            "trait Kept = Eq + Debug\ntype A = { b: u8 } deriving (Eq, Kept)",
            &["`Eq` is already implemented for `A`, or for some of these types"],
        )],
    );
    compare(
        "MOD-21",
        &[
            (
                "opaque type A = String deriving (Codec)",
                &["name the function of this module that checks the values, as in `Codec(parse)`"],
            ),
            (
                "type A = { b: u8 } deriving (Codec(check))",
                &["only an `opaque` type names a function that checks its values; write `Codec`"],
            ),
        ],
    );
    // Another name of the module comes before that of the library.
    let own = "trait Codec = Eq + Debug\ntype A = { b: fn() -> u8 } deriving (Codec)";
    let found = program::problems(&program::compile(own));
    assert!(
        found.iter().all(|problem| !problem.contains("Encode")),
        "{found:?}"
    );
    assert!(!found.is_empty());
}
