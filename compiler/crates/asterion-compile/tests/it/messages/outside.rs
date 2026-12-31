//! What the messages say about types whose values have no form outside of the program (TYP-26), about the
//! name of a variant there (TYP-102), and about names that a type does not have (TYP-103).

use crate::program;

/// Compares all problems of each program, each with its rule.
fn compare(cases: &[(&str, &[&str])]) {
    for (code, wanted) in cases {
        let found = program::problems(&program::compile(&program::with_derived(code)));
        let found = found.iter().map(|problem| {
            let said = problem.split_once(" error[");
            said.map_or(problem.as_str(), |(_, said)| said)
        });
        assert_eq!(found.collect::<Vec<_>>(), *wanted, "{code}");
    }
}

// [TYP-102]
#[test]
fn a_type_with_a_variant_that_holds_something_says_where_its_name_stands() {
    let needs = |clause: &str| {
        format!(
            "TYP-102] a value of `A` is an object outside, because `B` holds something, and the name \
             of the variant needs a field there; write what this field is called, as in `{clause}`"
        )
    };
    let both = needs("Codec(tag: \"type\")");
    let type_with = |clause: &str| format!("type A = B {{ c: u8 }} | D deriving ({clause})");
    compare(&[
        (&type_with("Codec"), &[&both]),
        // Both halves get one message, which has what each of them has already.
        (&type_with("Encode, Eq, Decode"), &[&both]),
        (
            &type_with("Decode(unknown: Ignored)"),
            &[&needs("Decode(tag: \"type\", unknown: Ignored)")],
        ),
        (
            &type_with("Codec(names: \"camelCase\")"),
            &[&needs("Codec(tag: \"type\", names: \"camelCase\")")],
        ),
        (
            "opaque type A = B { c: u8 } | D deriving (Encode, Decode(e))\nfn e(a: A) -> A { a }",
            &[&needs("Codec(e, tag: \"type\")")],
        ),
        (&type_with("Codec(tag: \"type\")"), &[]),
        // One whose variants hold nothing can be a text or an object.
        ("type A = B | D deriving (Codec)", &[]),
        ("type A = B | D deriving (Codec(tag: \"type\"))", &[]),
        // The database has it as a text in both cases.
        (
            "type A = B | D deriving (Codec(tag: \"type\"), ToSql, FromColumn)",
            &[],
        ),
    ]);
}

// [TYP-102]
#[test]
fn a_tag_that_says_nothing_or_two_things_is_an_error() {
    let same = "TYP-102] `Encode` and `Decode` of a type need the same `tag`, or it could not read \
                what it wrote; write `Codec(tag: \"b\")`";
    let empty = "TYP-102] the name after `tag:` is empty or has a character that cannot be shown, \
                 such as the end of a line";
    compare(&[
        (
            "type A = B | D deriving (Encode(tag: \"a\"), Decode(tag: \"b\"))",
            &[same],
        ),
        (
            "type A = B | D deriving (Encode, Decode(tag: \"b\"))",
            &[same],
        ),
        (
            "type A = { b: u8 } deriving (Codec(tag: \"type\"))",
            &[
                "TYP-102] `tag` is the field with the name of the variant, and this type has no \
               variants",
            ],
        ),
        (
            "type A = B | D deriving (ToSql(tag: \"type\"))",
            &[
                "TYP-102] `ToSql` writes no field with the name of a variant, so `tag` has no meaning \
               here; it stands after `Encode`, `Decode`, or `Codec`",
            ],
        ),
        ("type A = B | D deriving (Codec(tag: \"\"))", &[empty]),
        ("type A = B | D deriving (Codec(tag: \"\\n\"))", &[empty]),
    ]);
}

// [TYP-103]
#[test]
fn only_what_reads_fields_takes_no_notice_of_others() {
    compare(&[
        (
            "type A = { b: u8 } deriving (Encode(unknown: Ignored), Decode)",
            &[
                "TYP-103] `Encode` meets no names that the type does not have, so `unknown` has no \
               meaning here; it stands after `Decode` or `Codec`",
            ],
        ),
        (
            "type A = B | D deriving (Decode(unknown: Ignored))",
            &[
                "TYP-103] a value of this type is no object outside, so it has no names that could be \
               ignored",
            ],
        ),
        (
            "type A = B | D deriving (Decode(tag: \"type\", unknown: Ignored))",
            &[],
        ),
        (
            "type A = { b: u8 } deriving (Encode, Decode(unknown: Ignored))",
            &[],
        ),
    ]);
}

// [TYP-26]
#[test]
fn a_value_without_a_name_has_no_form_outside() {
    let nameless = |example: &str| {
        format!(
            "TYP-26] `B` holds a value without a name, and no other program could know what it is \
             called outside; give it a name, as in `{example}`"
        )
    };
    compare(&[
        (
            "type A = B(u8) | C deriving (Codec)",
            &[&nameless("B { value: u8 }")],
        ),
        (
            "type A = C | B(u8, Array[u8]) deriving (Encode(tag: \"type\"))",
            &[&nameless("B { first: u8, second: Array[u8] }")],
        ),
        // A log is for people, and nobody reads a value back from it.
        ("type A = B(u8) | C deriving (Eq, Debug)", &[]),
        ("type A = C | B(String) as _ deriving (Codec)", &[]),
    ]);
}

// [TYP-26], [PRG-298]
#[test]
fn an_option_in_an_option_and_other_keys_have_no_form_outside() {
    let lacks = |ty: &str| format!("TYP-26] `{ty}` does not implement `Encode`");
    let field = |ty: &str| {
        format!(
            "import std/encoding (Value)\nimport std/core/secret (Secret)\n\
             type Row = {{ a: u8 }} deriving (Eq, Ord, Encode)\n\
             type Name = One | Two deriving (Eq, Ord, Encode)\n\
             type Tagged = One | Two deriving (Eq, Ord, Encode(tag: \"type\"))\n\
             opaque type Maybe = Option[i32] deriving (Eq, Ord, Encode)\n\
             opaque type Id = i32 deriving (Eq, Ord, Encode)\n\
             type Box[T] = {{ inside: Option[T] }} deriving (Encode)\n\
             type A = {{ b: {ty} }} deriving (Encode)\n\
             fn _f(_a: Value, _b: Secret[Tagged]) -> Array[Maybe] {{ [] }}"
        )
    };
    for ty in [
        "Option[Option[i32]]",
        "Option[Value]",
        "Option[Unit]",
        "Option[Maybe]",
        "Map[Row, i32]",
        "Map[(i32, i32), i32]",
        "Map[Tagged, i32]",
        "Map[Maybe, i32]",
        "Map[Array[u8], i32]",
    ] {
        compare(&[(&field(ty), &[&lacks(ty)])]);
    }
    for ty in [
        "Option[Array[Option[i32]]]",
        "Option[Id]",
        "Map[Id, Value]",
        "Map[Name, Option[i32]]",
        "Map[f64, i32]",
        "Box[i32]",
    ] {
        compare(&[(&field(ty), &[])]);
    }
}
