//! What other programs see of the APIs of a package, and which changes of them callers that were
//! built earlier or later can still use.

use asterion_compile::{ApiChange, Apis, ReadError, ReadProblem, VersionChange};

use crate::program;

/// The APIs of a package with the module `lib`.
fn apis(text: &str) -> Apis {
    let compilation = program::compile(&format!("//! file: lib\n{}", program::with_derived(text)));
    let problems = program::problems(&compilation);
    assert!(problems.is_empty(), "{problems:?}");
    compilation.apis
}

/// Operations such as `fn add(input: Input) -> Unit does Fail[Kind]` as those of an API, where the failure is
/// a part of the result.
fn calls(operations: &str) -> String {
    let calls = operations.lines().map(|operation| {
        let (start, result) = operation.split_once(" -> ").expect("a result");
        let failure = result.split_once(" does Fail[");
        let result = failure.map_or_else(
            || result.to_owned(),
            |(result, failure)| format!("Result[{result}, {failure}"),
        );
        format!("{start} -> {result} does Fail[CallProblem]")
    });
    calls.collect::<Vec<_>>().join("\n")
}

/// A package with the API `Notes`, its types, and its operations.
fn package(types: &str, operations: &str) -> String {
    let stream = if operations.contains("Feed[") {
        ", Feed"
    } else {
        ""
    };
    let is_import = |line: &&str| line.starts_with("import ");
    let (imports, types): (Vec<_>, Vec<_>) = types.lines().partition(is_import);
    let (imports, types) = (imports.join("\n"), types.join("\n"));
    let operations = calls(operations);
    format!(
        "import std/net/remote (Api, CallProblem{stream})\n{imports}\n\
         pub type Problem = | Missing deriving (Eq, Debug, Codec)\n\
         {types}\n\
         pub effect Notes {{\n{operations}\n}}\n\
         pub let api: Api = remote.api(\"/api/notes\", version: \"1\")\n"
    )
}

/// How the API changed from `before` to `now`.
fn change(before: &str, now: &str) -> ApiChange {
    let changes = apis(now).changes_since(&apis(before));
    let mut all = changes.apis.into_iter();
    let change = all.next().expect("the API changed");
    assert!(all.next().is_none());
    change
}

/// What older and newer callers cannot use of the change from `before` to `now`, each as the
/// last word of its reason, such as `Refused`, and nothing if they can use it.
fn outcomes(before: (&str, &str), now: (&str, &str)) -> [Vec<String>; 2] {
    let change = change(&package(before.0, before.1), &package(now.0, now.1));
    let last = |reasons: &[String]| {
        let words = reasons.iter().map(|reason| {
            let word = reason.rsplit(' ').next().unwrap_or_default();
            word.trim_matches('`').to_owned()
        });
        words.collect::<Vec<_>>()
    };
    [last(&change.older), last(&change.newer)]
}

fn works() -> Vec<String> {
    Vec::new()
}

fn gets(outcome: &str) -> Vec<String> {
    vec![outcome.to_owned()]
}

const INPUT: &str =
    "pub type Input = { title: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
const ADD: &str = "fn add(input: Input) -> Unit";
const SHOWN: &str =
    "pub type Shown = { title: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
const SHOW: &str = "fn show() -> Shown";

// [PRG-265]
#[test]
fn the_description_has_every_part_that_reaches_the_other_program() {
    let text = "import std/encoding (Decode, DecodeError, Encode, Shaped, Value)\n\
        import std/net/remote (Api, CallProblem, Feed)\n\
        pub type Page[T] = { items: Array[T], next: Option[String] } deriving (Eq, Debug, Codec)\n\
        pub type Shape = | Dot | Line { x: i32, y: i32 } | Box { width: i32, height: i32 }\n  \
          deriving (Eq, Debug, Codec(tag: \"kind of \\\"shape\\\"\", unknown: Ignored))\n\
        pub type Name = String\n\
        pub opaque type Count = i32 deriving (Eq, Debug, Encode, Decode(count))\n\
        pub fn count(value: i32) -> Count does Fail[String] {\n  \
          if value >= 0 { Count(value) } else { Fail.raise(\"a count is not negative\") }\n\
        }\n\
        pub type Color = { red: u8 } deriving (Eq, Debug)\n\
        impl Encode for Color { fn encode(self) -> Value { self.red.encode() } }\n\
        impl Shaped for Color { fn shape() -> encoding.Shape { AnyValue } }\n\
        impl Decode for Color {\n  \
          fn decode(json: Value) -> Self does Fail[DecodeError] { Color { red: 0 } }\n\
        }\n\
        pub effect Drawing {\n  \
          fn draw(shape: Shape, color: Color, name: Name, at: (i32, i32), times: Count)\n    \
            -> Result[Page[Shape], String] does Fail[CallProblem]\n  \
          fn watch() -> Feed[Shape] does Fail[CallProblem]\n  \
          fn clear_all(note: Option[String]) -> Unit does Fail[CallProblem]\n\
        }\n\
        pub let api: Api = remote.api(\"/api/drawing\", version: \"3\")\n";
    let described = apis(text);
    assert_eq!(
        described.to_string(),
        "api lib.Drawing at \"/api/drawing\" version \"3\"\n  \
           call clear_all(note?: Option[String]) -> Unit\n  \
           call draw(at: (i32, i32), color: lib.Color, name: lib.Name, shape: lib.Shape, \
           times: lib.Count) -> lib.Page[lib.Shape] fails String\n  \
           call watch() -> stream lib.Shape\n  \
           type lib.Color = written by hand 85de712585dba186\n  \
           type lib.Count = i32 checked by lib.count bb4d26813456f3cd\n  \
           type lib.Name = String\n  \
           type lib.Page[_] = { items: Array[#0], next?: Option[String] }\n  \
           type lib.Shape = unknown ignored tag \"kind of \\\"shape\\\"\" | Box { height: i32, width: i32 } \
           | Dot | Line { x: i32, y: i32 }\n"
    );
    assert_eq!(Apis::read(&described.to_string()), Ok(described));
}

// [PRG-265]
#[test]
fn a_path_and_a_version_that_are_not_two_texts_are_not_read() {
    let read = |api: &str| {
        let effect = "pub effect Notes { fn count() -> i32 does Fail[CallProblem] }\n";
        let more = if api.is_empty() { "" } else { "Api, " };
        let import = format!("import std/net/remote ({more}CallProblem)\n");
        let described = apis(&format!("{import}{effect}{api}"));
        described.to_string().lines().next().map(str::to_owned)
    };
    // An effect without an `api` stays in its program.
    assert_eq!(read(""), None);
    let computed = "let version = \"2\"\npub let api: Api = remote.api(\"/api/notes\", version:)\n";
    assert_eq!(
        read(computed).as_deref(),
        Some("api lib.Notes at ? version ?")
    );
    let written = "pub let api: Api = remote.api(\n  version: \"2\",\n  path: \"/a\",\n)\n";
    assert_eq!(
        read(written).as_deref(),
        Some("api lib.Notes at \"/a\" version \"2\"")
    );
}

// [PRG-265]
#[test]
fn the_hash_of_a_checking_function_does_not_change_with_formatting_and_comments() {
    let checked = |function: &str| {
        let text = format!(
            "import std/net/remote (Api, CallProblem)\n\
             pub opaque type Count = i32 deriving (Eq, Debug, Encode, Decode(count))\n\
             {function}\n\
             pub effect Notes {{ fn add(count: Count) -> Unit does Fail[CallProblem] }}\n\
             pub let api: Api = remote.api(\"/api/notes\", version: \"1\")\n"
        );
        apis(&text).to_string()
    };
    let written = "pub fn count(value: i32) -> Count does Fail[String] {\n  \
        if value <= 99 { Count(value) } else { Fail.raise(\"too many\") }\n}";
    let formatted = "/// Checks it.\npub fn count(value: i32) -> Count does Fail[String] {\n  \
        // At most 99.\n  if value <= 99 {\n    Count(value)\n  } else {\n    \
        Fail.raise(\"too many\")\n  }\n}";
    let changed = written.replace("99", "9");
    assert_eq!(checked(written), checked(formatted));
    assert_ne!(checked(written), checked(&changed));
}

// [PRG-26]
#[test]
fn an_added_operation_breaks_only_newer_callers() {
    let now = format!("{ADD}\n{SHOW}");
    let found = outcomes(
        (&format!("{INPUT}\n{SHOWN}"), ADD),
        (&format!("{INPUT}\n{SHOWN}"), &now),
    );
    assert_eq!(found, [works(), gets("Refused")]);
}

// [PRG-26]
#[test]
fn a_removed_operation_breaks_only_older_callers() {
    let before = format!("{ADD}\n{SHOW}");
    let found = outcomes(
        (&format!("{INPUT}\n{SHOWN}"), &before),
        (&format!("{INPUT}\n{SHOWN}"), ADD),
    );
    assert_eq!(found, [gets("Refused"), works()]);
}

// [PRG-26]
#[test]
fn an_added_parameter_breaks_older_callers_unless_it_may_be_missing() {
    let one = "fn find(query: String) -> Unit";
    let required = "fn find(query: String, limit: i32) -> Unit";
    let optional = "fn find(query: String, limit: Option[i32]) -> Unit";
    assert_eq!(
        outcomes(("", one), ("", required)),
        [gets("Refused"), gets("told")]
    );
    // An older service answers as if it was not there, and nobody is told.
    assert_eq!(outcomes(("", one), ("", optional)), [works(), gets("told")]);
}

// [PRG-26]
#[test]
fn a_removed_parameter_breaks_newer_callers_unless_it_could_be_missing() {
    let one = "fn find(query: String) -> Unit";
    let required = "fn find(query: String, limit: i32) -> Unit";
    let optional = "fn find(query: String, limit: Option[i32]) -> Unit";
    assert_eq!(
        outcomes(("", required), ("", one)),
        [works(), gets("Refused")]
    );
    assert_eq!(outcomes(("", optional), ("", one)), [works(), works()]);
}

// [PRG-26]
#[test]
fn a_field_of_a_type_that_the_caller_sends_is_read_as_a_parameter() {
    let tagged = "pub type Input = { title: String, tag: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    let optional = "pub type Input = { title: String, tag: Option[String] } deriving (Eq, Debug, Codec(unknown: Ignored))";
    assert_eq!(
        outcomes((INPUT, ADD), (tagged, ADD)),
        [gets("Refused"), works()]
    );
    assert_eq!(outcomes((INPUT, ADD), (optional, ADD)), [works(), works()]);
    assert_eq!(
        outcomes((tagged, ADD), (INPUT, ADD)),
        [works(), gets("Refused")]
    );
}

// [PRG-26]
#[test]
fn an_added_field_of_an_answer_breaks_newer_callers_unless_it_may_be_missing() {
    let tagged = "pub type Shown = { title: String, tag: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    let optional = "pub type Shown = { title: String, tag: Option[String] } deriving (Eq, Debug, Codec(unknown: Ignored))";
    assert_eq!(
        outcomes((SHOWN, SHOW), (tagged, SHOW)),
        [works(), gets("Unreadable")]
    );
    assert_eq!(
        outcomes((SHOWN, SHOW), (optional, SHOW)),
        [works(), works()]
    );
}

// [PRG-26]
#[test]
fn a_removed_field_of_an_answer_breaks_older_callers_unless_it_could_be_missing() {
    let tagged = "pub type Shown = { title: String, tag: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    let optional = "pub type Shown = { title: String, tag: Option[String] } deriving (Eq, Debug, Codec(unknown: Ignored))";
    assert_eq!(
        outcomes((tagged, SHOW), (SHOWN, SHOW)),
        [gets("Unreadable"), works()]
    );
    assert_eq!(
        outcomes((optional, SHOW), (SHOWN, SHOW)),
        [works(), works()]
    );
}

// [PRG-26]
#[test]
fn a_variant_of_a_type_that_the_caller_sends_breaks_whoever_does_not_know_it() {
    let one = "pub type Kind = | Plain deriving (Eq, Debug, Codec)";
    let two = "pub type Kind = | Plain | Bold deriving (Eq, Debug, Codec)";
    let send = "fn add(kind: Kind) -> Unit";
    assert_eq!(
        outcomes((one, send), (two, send)),
        [works(), gets("Refused")]
    );
    assert_eq!(
        outcomes((two, send), (one, send)),
        [gets("Refused"), works()]
    );
}

// [PRG-26]
#[test]
fn a_variant_of_a_type_that_the_service_answers_breaks_whoever_does_not_know_it() {
    let one = "pub type Kind = | Plain deriving (Eq, Debug, Codec)";
    let two = "pub type Kind = | Plain | Bold deriving (Eq, Debug, Codec)";
    let answer = "fn kind() -> Kind";
    assert_eq!(
        outcomes((one, answer), (two, answer)),
        [gets("Unreadable"), works()]
    );
    assert_eq!(
        outcomes((two, answer), (one, answer)),
        [works(), gets("Unreadable")]
    );
    // A failure is an answer too.
    let fails = "fn add(input: Input) -> Unit does Fail[Kind]";
    let (before, now) = (format!("{INPUT}\n{one}"), format!("{INPUT}\n{two}"));
    assert_eq!(
        outcomes((&before, fails), (&now, fails)),
        [gets("Unreadable"), works()]
    );
}

// [PRG-26]
#[test]
fn a_field_with_another_name_is_one_removed_and_one_added() {
    let renamed =
        "pub type Input = { heading: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    assert_eq!(
        outcomes((INPUT, ADD), (renamed, ADD)),
        [gets("Refused"), gets("Refused")]
    );
    let renamed =
        "pub type Shown = { heading: String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    let found = outcomes((SHOWN, SHOW), (renamed, SHOW));
    assert_eq!(found, [gets("Unreadable"), gets("Unreadable")]);
}

// [PRG-265], [PRG-26], [TYP-82]
#[test]
fn a_reader_that_takes_all_other_names_can_use_new_variants() {
    let kind = |variants: &str| format!("pub type Kind = {variants} deriving (Eq, Debug, Codec)\n");
    let (two, three) = (kind("One | Two"), kind("One | Two | Three"));
    let open = kind("One | Two | Other(String) as _");
    let open_with_three = kind("One | Two | Three | Rest(String) as _");
    let answers = "fn show() -> Kind";
    let sends = "fn add(kind: Kind) -> Unit";
    // The caller reads an answer, and the service what is sent.
    let changed = |before: &str, now: &str| {
        [answers, sends].map(|function| outcomes((before, function), (now, function)))
    };
    let all_work = [[works(), works()], [works(), works()]];
    assert_eq!(changed(&open, &open_with_three), all_work);
    assert_eq!(changed(&open_with_three, &open), all_work);
    // Who writes all names needs a reader that takes them.
    let only_the_new_reads_all = [[gets("Unreadable"), works()], [works(), gets("Refused")]];
    assert_eq!(changed(&two, &open), only_the_new_reads_all);
    assert_eq!(changed(&two, &three), only_the_new_reads_all);
    // Such a type reads every text, and a text every value of it.
    let text = "pub type Kind = String\n";
    assert_eq!(changed(&open, text), all_work);
    assert_eq!(changed(text, &open), all_work);
    assert_eq!(changed(&two, text), only_the_new_reads_all);

    let odd = kind("Zed | Star as \"*\" | Other(String) as _");
    let described = apis(&package(&odd, answers));
    let text = described.to_string();
    assert!(text.contains("= | \"*\" | Zed | *\n"), "{text}");
    assert_eq!(Apis::read(&text), Ok(described));
}

// [PRG-26], [TYP-67]
#[test]
fn only_the_name_for_the_outside_reaches_the_other_program() {
    let renamed = "pub type Input = { heading as \"title\": String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    let same = apis(&package(renamed, ADD)).changes_since(&apis(&package(INPUT, ADD)));
    assert!(same.is_empty(), "{same:?}");
    let outside = "pub type Input = { title as \"heading\": String } deriving (Eq, Debug, Codec(unknown: Ignored))";
    assert_eq!(
        outcomes((INPUT, ADD), (outside, ADD)),
        [gets("Refused"), gets("Refused")]
    );
    let odd = "pub type Input =\n  \
        | NoTitle | Named { first_name: String, other as \"a \\\"b\\\"\": String }\n  \
        deriving (Eq, Debug, Codec(tag: \"type\", names: \"camelCase\"))";
    let described = apis(&package(odd, ADD));
    let text = described.to_string();
    let shape = "= tag \"type\" | named { \"a \\\"b\\\"\": String, firstName: String } | noTitle\n";
    assert!(text.contains(shape), "{text}");
    assert_eq!(Apis::read(&text), Ok(described));
}

// [PRG-26]
#[test]
fn a_type_with_another_name_is_the_same_on_the_way() {
    let renamed = "pub type Entry = { title: String } deriving (Eq, Debug, Codec)";
    let change = change(
        &package(&format!("{INPUT}\n{SHOWN}"), &format!("{ADD}\n{SHOW}")),
        &package(
            &format!("{renamed}\n{SHOWN}"),
            &format!("fn add(input: Entry) -> Unit\n{SHOW}"),
        ),
    );
    assert!(!change.added.is_empty());
    assert_eq!([change.older, change.newer], [works(), works()]);
}

// [PRG-26], [TYP-103]
#[test]
fn another_field_breaks_whoever_does_not_know_it_and_says_nothing_about_it() {
    let strict = |ty: &str| ty.replace("Codec(unknown: Ignored)", "Codec");
    let (sent, shown) = (strict(INPUT), strict(SHOWN));
    let more = |ty: &str| ty.replace("title: String", "title: String, tag: Option[String]");
    let (more_sent, more_shown) = (more(&sent), more(&shown));
    assert_eq!(
        outcomes((&sent, ADD), (&more_sent, ADD)),
        [works(), gets("Refused")]
    );
    assert_eq!(
        outcomes((&more_sent, ADD), (&sent, ADD)),
        [gets("Refused"), works()]
    );
    assert_eq!(
        outcomes((&shown, SHOW), (&more_shown, SHOW)),
        [gets("Unreadable"), works()]
    );
    // It counts what the type of the side says that reads.
    let ready = more_shown.replace("Codec", "Codec(unknown: Ignored)");
    assert_eq!(
        outcomes((SHOWN, SHOW), (&more_shown, SHOW)),
        [works(), works()]
    );
    assert_eq!(
        outcomes((&shown, SHOW), (&ready, SHOW)),
        [gets("Unreadable"), works()]
    );
    let change = change(&package(&shown, SHOW), &package(&more_shown, SHOW));
    assert_eq!(
        change.older,
        [
            "the service sends the field `tag` of `lib.Shown`, which an older caller does not know, \
             and its type has no `unknown: Ignored`: `Unreadable`"
        ]
    );
}

// [PRG-26], [TYP-102]
#[test]
fn another_tag_breaks_both_sides() {
    let kind = |tag: &str| {
        let variants = "Plain | Other { name: String }";
        format!("pub type Kind = {variants} deriving (Eq, Debug, Codec(tag: \"{tag}\"))")
    };
    let names = "pub type Kind = | Plain deriving (Eq, Debug, Codec)";
    let send = "fn add(kind: Kind) -> Unit";
    let both = [gets("Refused"), gets("Refused")];
    assert_eq!(outcomes((&kind("a"), send), (&kind("b"), send)), both);
    assert_eq!(outcomes((names, send), (&kind("a"), send)), both);
    assert_eq!(outcomes((&kind("a"), send), (names, send)), both);
}

// [PRG-26]
#[test]
fn a_wider_type_breaks_whoever_reads_the_narrower_one() {
    let small = "fn add(count: u8) -> Unit";
    let large = "fn add(count: i32) -> Unit";
    let maybe = "fn add(count: Option[u8]) -> Unit";
    assert_eq!(
        outcomes(("", small), ("", large)),
        [works(), gets("Refused")]
    );
    assert_eq!(
        outcomes(("", small), ("", maybe)),
        [works(), gets("Refused")]
    );
    assert_eq!(
        outcomes(("", large), ("", small)),
        [gets("Refused"), works()]
    );
    let small = "fn count() -> u8";
    let large = "fn count() -> i32";
    let maybe = "fn count() -> Option[u8]";
    assert_eq!(
        outcomes(("", small), ("", large)),
        [gets("Unreadable"), works()]
    );
    assert_eq!(
        outcomes(("", small), ("", maybe)),
        [gets("Unreadable"), works()]
    );
    assert_eq!(
        outcomes(("", large), ("", small)),
        [works(), gets("Unreadable")]
    );
    // Every number is a number (PRG-298), but for one in quotes.
    let larger = "fn count() -> i64";
    for largest in ["fn count() -> i64", "fn count() -> Decimal"] {
        let decimal = "import std/core/decimal (Decimal)\npub type Sum = { sum: Decimal }";
        assert_eq!(
            outcomes((decimal, largest), (decimal, large)),
            [works(), gets("Unreadable")]
        );
    }
    let quoted = "fn count() -> Quoted[i64]";
    let import = "import std/encoding (Quoted)\npub type Id = { id: Quoted[i64] }";
    assert_eq!(
        outcomes((import, larger), (import, quoted)),
        [gets("Unreadable"), gets("Unreadable")]
    );
}

// [PRG-26], [TYP-26]
#[test]
fn bytes_are_one_text_and_no_other_array_reads_them() {
    let bytes = "fn send(all: Array[u8]) -> Unit";
    for others in [
        "fn send(all: Array[i32]) -> Unit",
        "fn send(all: Array[Option[u8]]) -> Unit",
    ] {
        let both = [gets("Refused"), gets("Refused")];
        assert_eq!(outcomes(("", bytes), ("", others)), both, "{others}");
    }
    // A set of bytes is an array of numbers.
    let list = "fn send(all: Set[u8]) -> Unit";
    let larger = "fn send(all: Set[i32]) -> Unit";
    assert_eq!(
        outcomes(("", list), ("", larger)),
        [works(), gets("Refused")]
    );
    let small = "fn send(all: Array[i8]) -> Unit";
    let large = "fn send(all: Array[i32]) -> Unit";
    assert_eq!(
        outcomes(("", small), ("", large)),
        [works(), gets("Refused")]
    );
}

// [PRG-26], [TYP-26]
#[test]
fn a_type_of_names_is_text() {
    let names = "pub type Kind = Plain | Bold deriving (Eq, Ord, Debug, Codec)";
    let holds = "pub type Kind = Plain | Bold | Other { name: String }\n  \
        deriving (Eq, Ord, Debug, Codec(tag: \"type\"))";
    let text = "fn add(kind: String) -> Unit";
    let kind = "fn add(kind: Kind) -> Unit";
    assert_eq!(
        outcomes((names, kind), (names, text)),
        [works(), gets("Refused")]
    );
    assert_eq!(
        outcomes((holds, kind), (holds, text)),
        [gets("Refused"), gets("Refused")]
    );
}

// [PRG-26]
#[test]
fn another_type_breaks_both() {
    let text = "fn add(count: String) -> Unit";
    let number = "fn add(count: i32) -> Unit";
    assert_eq!(
        outcomes(("", text), ("", number)),
        [gets("Refused"), gets("Refused")]
    );
}

// [PRG-26]
#[test]
fn a_failure_breaks_whoever_cannot_read_it() {
    let plain = "fn add(input: Input) -> Unit";
    let fails = "fn add(input: Input) -> Unit does Fail[Problem]";
    assert_eq!(
        outcomes((INPUT, plain), (INPUT, fails)),
        [gets("Unreadable"), works()]
    );
    assert_eq!(
        outcomes((INPUT, fails), (INPUT, plain)),
        [works(), gets("Unreadable")]
    );
}

// [PRG-26]
#[test]
fn a_stream_instead_of_one_value_breaks_both() {
    let one = "fn changes() -> Shown";
    let stream = "fn changes() -> Feed[Shown]";
    let both = [gets("Unreadable"), gets("Unreadable")];
    assert_eq!(outcomes((SHOWN, one), (SHOWN, stream)), both);
    assert_eq!(outcomes((SHOWN, stream), (SHOWN, one)), both);
}

// [PRG-26]
#[test]
fn another_path_breaks_both() {
    let before = package(INPUT, ADD);
    let now = before.replace("/api/notes", "/api/notes2");
    let change = change(&before, &now);
    assert_eq!(change.older.len(), 1);
    assert_eq!(change.newer.len(), 1);
    assert_eq!(change.version, VersionChange::Same("1".to_owned()));
    assert!(change.needs_version());
}

// [PRG-26]
#[test]
fn a_changed_checking_function_asks_a_person_to_look() {
    let checked = |limit: &str| {
        let types = format!(
            "pub opaque type Count = i32 deriving (Eq, Debug, Encode, Decode(count))\n\
             pub fn count(value: i32) -> Count does Fail[String] {{\n  \
               if value <= {limit} {{ Count(value) }} else {{ Fail.raise(\"too many\") }}\n\
             }}"
        );
        package(&types, "fn add(count: Count) -> Unit")
    };
    let change = change(&checked("99"), &checked("9"));
    assert_eq!(
        [change.older.clone(), change.newer.clone()],
        [works(), works()]
    );
    assert_eq!(
        change.notices,
        [
            "the function `lib.count` that checks `lib.Count` changed: if it accepts less than \
          before, a caller or a service that is not updated can send what it refuses, and the \
          version has to change"
        ]
    );
    assert!(!change.needs_version());
}

// [PRG-26]
#[test]
fn a_value_that_gets_a_check_asks_a_person_to_look() {
    let types = "pub opaque type Title = String deriving (Eq, Debug, Encode, Decode(title))\n\
                 pub fn title(text: String) -> Title does Fail[String] {\n  \
                   if text.is_empty() { Fail.raise(\"empty\") } else { Title(text) }\n\
                 }";
    let change = change(
        &package("", "fn add(title: String) -> Unit"),
        &package(types, "fn add(title: Title) -> Unit"),
    );
    assert_eq!(
        [change.older.clone(), change.newer.clone()],
        [works(), works()]
    );
    assert_eq!(
        change.notices,
        [
            "`lib.Title` is checked by `lib.title`, which the accepted API does not have: if it \
          refuses what was accepted before, the version has to change"
        ]
    );
}

// [PRG-26]
#[test]
fn a_change_that_older_callers_cannot_use_needs_another_version() {
    let accepted = package(SHOWN, &format!("{SHOW}\nfn count() -> i32"));
    let removed = package(SHOWN, SHOW);
    assert!(change(&accepted, &removed).needs_version());
    let versioned = removed.replace("version: \"1\"", "version: \"2\"");
    let change = change(&accepted, &versioned);
    assert_eq!(
        change.version,
        VersionChange::Changed {
            before: "1".to_owned(),
            now: "2".to_owned()
        }
    );
    assert!(!change.needs_version());
}

// [PRG-26]
#[test]
fn a_description_that_cannot_be_read_names_its_line() {
    let api = "api lib.Notes at \"/api/notes\" version \"1\"\n";
    let error = |text: &str| Apis::read(text).err().map(|error| error.to_string());
    let read = |text: &str, line, problem| {
        assert_eq!(Apis::read(text), Err(ReadError { line, problem }), "{text}");
    };
    read("  call count() -> i32\n", 1, ReadProblem::OutsideApi);
    read(
        &format!("{api}  fn count() -> i32\n"),
        2,
        ReadProblem::Unknown,
    );
    read(
        &format!("{api}\n  call count( -> i32\n"),
        3,
        ReadProblem::Form,
    );
    read(
        &format!("{api}  type lib.A = {{ a i32 }}\n"),
        2,
        ReadProblem::Form,
    );
    read("api lib.Notes at /api/notes\n", 1, ReadProblem::Form);
    assert_eq!(
        error("  call count() -> i32\n").as_deref(),
        Some("line 1 comes before the first `api`")
    );
    assert_eq!(
        error(&format!("{api}  fn count() -> i32\n")).as_deref(),
        Some("line 2 is not `api`, `call`, `read`, or `type`")
    );
    let commented = format!("# A comment.\n{api}  call count() -> i32\n");
    assert!(Apis::read(&commented).is_ok());
}

/// `package` with an operation that only reads.
fn package_with_reads(types: &str, operations: &str, reads: &str) -> String {
    let version = "version: \"1\"";
    package(types, operations).replace(version, &format!("{version}, reads: [\"{reads}\"]"))
}

// [PRG-265]
#[test]
fn an_operation_that_only_reads_is_described_as_read() {
    let text = package_with_reads(
        SHOWN,
        &format!("{SHOW}\nfn rename(title: String) -> Unit"),
        "show",
    );
    let described = apis(&text);
    assert_eq!(
        described.to_string(),
        "api lib.Notes at \"/api/notes\" version \"1\"\n  \
           call rename(title: String) -> Unit\n  \
           read show() -> lib.Shown\n  \
           type lib.Shown = unknown ignored { title: String }\n"
    );
    assert_eq!(Apis::read(&described.to_string()), Ok(described));
}

// [PRG-26]
#[test]
fn marking_a_read_breaks_only_newer_callers_and_unmarking_it_older_ones() {
    let call = package(SHOWN, SHOW);
    let read = package_with_reads(SHOWN, SHOW, "show");
    let marked = change(&call, &read);
    assert!(marked.older.is_empty(), "{:?}", marked.older);
    assert_eq!(
        marked.newer,
        [
            "a newer caller sends `show` with `GET`, as an operation that only reads, and an older \
          service takes it only with `POST`: `Refused`"
        ]
    );
    assert!(!marked.needs_version());
    let unmarked = change(&read, &call);
    assert!(unmarked.newer.is_empty(), "{:?}", unmarked.newer);
    assert_eq!(unmarked.older.len(), 1);
    assert!(unmarked.needs_version());
}
