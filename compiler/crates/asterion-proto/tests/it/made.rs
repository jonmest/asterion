//! What is made from files.

use asterion_proto::Module;

use super::make;

/// The module of the only file, or the problem as a failed test.
fn first(path: &str, text: &str) -> Module {
    let made = make(&[(path, text)]).map(|modules| modules.into_iter().next());
    match made {
        Ok(Some(module)) => module,
        Ok(None) => panic!("no module"),
        Err(problem) => panic!("{problem}"),
    }
}

/// The code for a file.
fn module(text: &str) -> String {
    first("shop/a.proto", text).text
}

/// Whether the code has these lines one after the other, whatever is before them.
fn has(code: &str, lines: &[&str]) -> bool {
    let all: Vec<&str> = code.lines().map(str::trim).collect();
    all.windows(lines.len()).any(|found| found == lines)
}

// [PRG-74]
#[test]
fn a_message_of_a_choice_is_read_without_what_was_before_another_field_of_it() {
    let code = module(
        "syntax = \"proto3\";\nmessage A {\n  oneof one { A a = 1; string b = 2; A c = 3; }\n  oneof \
         only { A d = 4; }\n}\n",
    );
    for line in [
        "1 => Some(AOne.A(read.read_chosen(1, [2, 3], coding.message())?))",
        "2 => Some(AOne.B(read.read_one(2, coding.string)?))",
        "3 => Some(AOne.C(read.read_chosen(3, [1, 2], coding.message())?))",
        "4 => Some(AOnly.D(read.read_one(4, coding.message())?))",
    ] {
        assert!(has(&code, &[line]), "{line} in {code}");
    }
}

// [PRG-74]
#[test]
fn messages_become_records() {
    let code = module(
        "syntax = \"proto3\";\npackage a.b;\n// A cup.\nmessage Cup {\n  // Its size.\n  int32 maxSize = 1;\n  \
         optional string note = 2;\n  repeated Cup cups = 3;\n  map<string, bytes> parts = 4;\n  Kind \
         type = 5;\n  oneof inside { Cup cup = 6; string text = 7; }\n  enum Kind { KIND_NONE = 0; \
         KIND_BIG = 3; }\n}\n",
    );
    let record = [
        "/// A cup.",
        "pub type Cup = {",
        "/// Its size.",
        "max_size: i32,",
        "note: Option[String],",
        "cups: Array[Cup],",
        "parts: Map[String, Array[u8]],",
        "type: CupKind,",
        "inside: Option[CupInside],",
        "/// The fields that the program does not know.",
        "unknown: proto.Unknown,",
        "} deriving (Eq, Debug)",
    ];
    assert!(has(&code, &record), "{code}");
    assert!(has(
        &code,
        &["pub type CupInside =", "| Cup(Cup)", "| Text(String)"]
    ));
    assert!(has(&code, &["pub type CupKind =", "| None_", "| Big"]));
    assert!(has(
        &code,
        &["None_ => 0", "Big => 3", "Other(number) => number"]
    ));
    // A variant with the name of a type is written with its own type.
    assert!(
        code.contains("Some(CupInside.Cup(value)) => coding.always(6, coding.message(), value)")
    );
}

// [PRG-74]
#[test]
fn whether_a_field_can_be_missing_depends_on_the_file() {
    let old = module(
        "syntax = \"proto2\";\nmessage A {\n  required int32 a = 1;\n  optional int32 b = 2 [default = \
         5];\n  repeated int32 c = 3;\n  optional group D = 4 { optional int32 e = 1; }\n}\n",
    );
    for line in [
        "coding.always(1, coding.int32, self.a),",
        "coding.optional(2, coding.int32, self.b),",
        "coding.repeated(3, coding.int32, self.c),",
        "coding.optional(4, coding.group(), self.d),",
        "/// Without it, the value is `5`.",
    ] {
        assert!(has(&old, &[line]), "{line}");
    }
    let edition = module(
        "edition = \"2023\";\nmessage A {\n  int32 a = 1;\n  int32 b = 2 [features.field_presence = \
         IMPLICIT];\n  repeated int32 c = 3;\n  repeated int32 d = 4 \
         [features.repeated_field_encoding = EXPANDED];\n}\n",
    );
    for line in [
        "coding.optional(1, coding.int32, self.a),",
        "coding.one(2, coding.int32, self.b),",
        "coding.packed(3, coding.int32, self.c),",
        "coding.repeated(4, coding.int32, self.d),",
    ] {
        assert!(has(&edition, &[line]), "{line}");
    }
}

// [PRG-75]
#[test]
fn services_become_effects() {
    let code = module(
        "syntax = \"proto3\";\npackage a;\nimport \"google/protobuf/empty.proto\";\nmessage Tea {}\n// \
         Makes tea.\nservice TeaService {\n  rpc MakeTea(Tea) returns (google.protobuf.Empty);\n  rpc \
         Pour(stream Tea) returns (stream Tea) { option deprecated = true; }\n}\n",
    );
    let effect = [
        "/// Makes tea.",
        "pub effect TeaService {",
        "fn make_tea(request: Tea) -> well_known.Empty does Fail[grpc.Status]",
        "/// Do not use it any more: it is there for older programs.",
        "fn pour(requests: grpc.MessageStream[Tea]) -> grpc.MessageStream[Tea]",
        "}",
    ];
    assert!(has(&code, &effect), "{code}");
    assert!(code.contains("pub fn tea_service_at[T, E]("));
    // The handler can fail in ways of its own, and then only its call does.
    assert!(code.contains("pub fn tea_service["));
    assert!(code.contains("Fail[grpc.Status]") && code.contains("Fail[Z]"));
    assert!(code.contains("})?,") || code.contains("})?)"));
    assert!(code.contains("stubs.ask(target, \"/a.TeaService/MakeTea\", request)"));
    assert!(code.contains(
        "\"Pour\" => call.answer_many_with_many(fn(requests) TeaService.pour(requests))"
    ));
}

// [PRG-74]
#[test]
fn the_name_of_a_module_is_one_of_the_language() {
    let make = |path: &str| {
        make(&[(path, "syntax = \"proto3\";")]).unwrap()[0]
            .path
            .clone()
    };
    assert_eq!(make("shop/v1/tea-pot.proto"), "shop/v1/tea_pot");
    assert_eq!(make("Match/type.proto"), "match_/type");
    assert_eq!(make("cup_test.proto"), "cup_test_");
}

// [LEX-26]
#[test]
fn a_comment_with_a_sign_that_turns_text_around_becomes_code() {
    let code =
        module("syntax = \"proto3\";\n// Reads \u{202e} back.\nmessage A { int32 b = 1; }\n");
    assert!(has(&code, &["/// Reads \\u{202e} back."]), "{code}");
}
