//! How often the bytes of a text are copied on their way through a program (ARC-11, decision 0138).
//!
//! What is copied nearly always ends in a new object, or in memory that the runtime library takes for itself. So a test
//! runs a program with a text and with one that is longer, and compares the bytes that both took: 1 byte for each byte of
//! the text is one copy, and 8 are an array of `u8`. A number here only goes down. Needs the runtime library next to `asterion`: `just runtime`.

use super::waste::{self, Made};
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
    /// The first line of `main`.
    with: &'static str,
    /// What it makes of `text` once, before the rounds.
    before: &'static str,
    /// A `usize` of what each round does.
    round: &'static str,
    /// How many tenths of a byte the objects of one round have for each byte of the text.
    objects: u64,
    /// The same for the memory that the runtime library took for itself, also to read what comes from outside.
    aside: u64,
}

const ITEM: &str = "import std/encoding (Codec)
import std/encoding/json

type Item = { name: String } deriving (Codec)";

const FILES: &str = "import std/system/files";

const ROWS: &str = "import std/database (sql)
import std/database/sqlite";

/// Each way, with what it needs now.
const WAYS: [Way; 10] = [
    Way {
        name: "to_bytes",
        declarations: "",
        with: "",
        before: "text",
        round: "from.to_bytes().len()",
        objects: 80,
        aside: 0,
    },
    Way {
        name: "from_bytes",
        declarations: "",
        with: "",
        before: "text.to_bytes()",
        round: "String.from_bytes(from).unwrap_or(\"\").byte_len()",
        objects: 10,
        aside: 10,
    },
    Way {
        name: "split_once",
        declarations: "",
        with: "",
        before: "\"name: ${text}\"",
        round: "from.split_once(\": \").map(fn(pair) pair.1.byte_len()).unwrap_or(0)",
        objects: 10,
        aside: 0,
    },
    Way {
        name: "lines",
        declarations: "",
        with: "",
        before: "\"${text}\\n${text}\\n\"",
        round: "from.lines().len()",
        objects: 20,
        aside: 0,
    },
    Way {
        name: "join_one",
        declarations: "",
        with: "",
        before: "[text]",
        round: "from.join(\", \").byte_len()",
        objects: 0,
        aside: 0,
    },
    Way {
        name: "body_to_record",
        declarations: ITEM,
        with: "",
        before: "json.encode(Item { name: text }).to_bytes()",
        round: "json.decode_bytes(from).map(fn(item: Item) item.name.byte_len()).unwrap_or(0)",
        objects: 20,
        aside: 10,
    },
    Way {
        name: "record_to_text",
        declarations: ITEM,
        with: "",
        before: "Item { name: text }",
        round: "json.encode(from).byte_len()",
        objects: 11,
        aside: 0,
    },
    Way {
        name: "record_to_answer",
        declarations: ITEM,
        with: "",
        before: "Item { name: text }",
        round: "json.encode(from).to_bytes().len()",
        objects: 91,
        aside: 0,
    },
    Way {
        name: "read_text",
        declarations: FILES,
        with: "",
        before: "{ files.write_text(\"FILE\", text)?; \"FILE\" }",
        round: "files.read_text(from)?.byte_len()",
        objects: 90,
        aside: 10,
    },
    Way {
        name: "row_to_field",
        declarations: ROWS,
        with: "with sqlite.in_memory",
        before: "text",
        round: "database.query_one(sql\"select ${from}\").map(fn(name: String) name.byte_len())?",
        objects: 20,
        aside: 0,
    },
];

/// What a program made whose text has this many bytes.
fn made(way: &Way, length: u64) -> Made {
    let place = folder::empty(&format!("copies_of_{}", way.name)).join("text.txt");
    let main = format!(
        "  {}
  let text = \"a\".repeat({length})
  let from = {}
  let mut sum: usize = 0
  for _ in 0..{ROUNDS} {{ sum += {} }}
  print_line(\"${{sum}}\")",
        way.with,
        way.before.replace("FILE", place.to_str().unwrap()),
        way.round
    );
    let name = format!("copies_{}_{length}", way.name);
    waste::made(&waste::written(&name, way.declarations, &main), None)
}

// [ARC-11]
#[test]
fn a_text_is_copied_only_as_often_as_is_written_here() {
    let mut wrong = Vec::new();
    for way in &WAYS {
        let [short, long] = [SHORT, LONG].map(|length| made(way, length));
        // To the nearest tenth: what comes with a text is a few bytes longer for a long one.
        let tenths = |short: u64, long: u64| {
            (long.saturating_sub(short) * 10 / ROUNDS + (LONG - SHORT) / 2) / (LONG - SHORT)
        };
        let found = [
            tenths(short.bytes, long.bytes),
            tenths(short.aside, long.aside),
        ];
        let expected = [way.objects, way.aside];
        if found != expected {
            wrong.push(format!("{}: {found:?} and not {expected:?}", way.name));
        }
    }
    assert!(
        wrong.is_empty(),
        "tenths of a byte, in objects and aside: {wrong:#?}"
    );
}
