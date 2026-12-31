//! How often the bytes of a text are copied on their way through a program (ARC-11, decision 0138).
//!
//! What is copied nearly always ends in a new object. So a test runs a program with a text and with one that is
//! longer, and compares the bytes of the objects that both made: 1 byte for each byte of the text is one copy, and 8 are
//! an array of `u8`. A number here only goes down. Needs the runtime library next to `asterion`: `just runtime`.

use super::waste;
use crate::files::folder;

/// How many bytes the two texts have. The objects that a program makes besides are the same.
const SHORT: u64 = 1_000;
const LONG: u64 = 9_000;

/// How often a program does the same.
const ROUNDS: u64 = 1_000;

/// A way of a text through a program.
struct Way {
    name: &'static str,
    /// What the program declares, imports first.
    declarations: &'static str,
    /// What it makes of `text` once, before the rounds.
    before: &'static str,
    /// A `usize` of what each round does.
    round: &'static str,
    /// How many tenths of a byte the objects of one round have for each byte of the text.
    tenths: u64,
}

const ITEM: &str = "import std/encoding (Codec)
import std/encoding/json

type Item = { name: String } deriving (Codec)";

const FILES: &str = "import std/system/files";

/// Each way, with what it needs now.
const WAYS: [Way; 9] = [
    Way {
        name: "to_bytes",
        declarations: "",
        before: "text",
        round: "from.to_bytes().len()",
        tenths: 80,
    },
    Way {
        name: "from_bytes",
        declarations: "",
        before: "text.to_bytes()",
        round: "String.from_bytes(from).unwrap_or(\"\").byte_len()",
        tenths: 10,
    },
    Way {
        name: "split_once",
        declarations: "",
        before: "\"name: ${text}\"",
        round: "from.split_once(\": \").map(fn(pair) pair.1.byte_len()).unwrap_or(0)",
        tenths: 10,
    },
    Way {
        name: "lines",
        declarations: "",
        before: "\"${text}\\n${text}\\n\"",
        round: "from.lines().len()",
        tenths: 20,
    },
    Way {
        name: "join_one",
        declarations: "",
        before: "[text]",
        round: "from.join(\", \").byte_len()",
        tenths: 0,
    },
    Way {
        name: "body_to_record",
        declarations: ITEM,
        before: "json.encode(Item { name: text }).to_bytes()",
        round: "json.decode_bytes(from).map(fn(item: Item) item.name.byte_len()).unwrap_or(0)",
        tenths: 20,
    },
    Way {
        name: "record_to_text",
        declarations: ITEM,
        before: "Item { name: text }",
        round: "json.encode(from).byte_len()",
        tenths: 11,
    },
    Way {
        name: "record_to_answer",
        declarations: ITEM,
        before: "Item { name: text }",
        round: "json.encode(from).to_bytes().len()",
        tenths: 91,
    },
    Way {
        name: "read_text",
        declarations: FILES,
        before: "{ files.write_text(\"FILE\", text)?; \"FILE\" }",
        round: "files.read_text(from)?.byte_len()",
        tenths: 90,
    },
];

/// The bytes of the objects that a program made, whose text has this many bytes.
fn bytes(way: &Way, length: u64) -> u64 {
    let place = folder::empty(&format!("copies_of_{}", way.name)).join("text.txt");
    let main = format!(
        "  let text = \"a\".repeat({length})
  let from = {}
  let mut sum: usize = 0
  for _ in 0..{ROUNDS} {{ sum += {} }}
  print_line(\"${{sum}}\")",
        way.before.replace("FILE", place.to_str().unwrap()),
        way.round
    );
    let name = format!("copies_{}_{length}", way.name);
    let made = waste::made(&waste::written(&name, way.declarations, &main), None);
    made.bytes
}

// [ARC-11]
#[test]
fn a_text_is_copied_only_as_often_as_is_written_here() {
    let mut wrong = Vec::new();
    for way in &WAYS {
        let more = bytes(way, LONG) - bytes(way, SHORT);
        // To the nearest tenth: what comes with a text is a few bytes longer for a long one.
        let tenths = (more * 10 / ROUNDS + (LONG - SHORT) / 2) / (LONG - SHORT);
        if tenths != way.tenths {
            wrong.push(format!("{}: {tenths} and not {}", way.name, way.tenths));
        }
    }
    assert!(wrong.is_empty(), "tenths of a byte: {wrong:#?}");
}
